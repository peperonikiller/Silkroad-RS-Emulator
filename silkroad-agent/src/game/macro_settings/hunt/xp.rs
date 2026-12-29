use std::collections::VecDeque;

/// Session gains stay monotonic across level-ups. Only the remaining XP is level-specific.
#[derive(Default)]
pub(super) struct Pace {
    samples: VecDeque<(u64, u64)>,
    last_gain: u64,
}

impl Pace {
    pub(super) fn estimate(&mut self, elapsed: u64, gained: u64, remaining: u64) -> Option<u64> {
        let samples = &mut self.samples;
        if samples.is_empty() {
            samples.push_back((0, 0));
        }
        let &(last, previous) = samples.back()?;
        if elapsed.saturating_sub(last) >= 120 {
            // A reporting gap gives us no evidence of recent activity.
            samples.clear();
            samples.push_back((elapsed, gained));
            self.last_gain = elapsed;
            return None;
        }
        if gained > previous {
            self.last_gain = elapsed;
        }
        if elapsed.saturating_sub(self.last_gain) >= 120 {
            samples.clear();
            samples.push_back((elapsed, gained));
            return None;
        }
        // One snapshot per five seconds, even if the status poll runs faster.
        if elapsed >= last + 5 {
            samples.push_back((elapsed, gained));
        }
        while samples.front().is_some_and(|&(t, _)| elapsed - t > 300) {
            samples.pop_front();
        }
        let &(start, base) = samples.front()?;
        let seconds = elapsed - start;
        let xp = gained.checked_sub(base)?;
        if seconds < 30 || xp == 0 || remaining == 0 {
            return None;
        }
        u64::try_from((u128::from(remaining) * u128::from(seconds)).div_ceil(u128::from(xp))).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_level_rollover_and_idle() {
        let mut pace = Pace::default();
        assert_eq!(pace.estimate(0, 0, 1000), None);
        assert_eq!(pace.estimate(20, 100, 900), None);
        assert_eq!(pace.estimate(30, 300, 700), Some(70));
        assert_eq!(pace.estimate(100, 1000, 2001), Some(201));
        assert_eq!(pace.estimate(160, 1000, 2001), Some(321));
        assert_eq!(pace.estimate(220, 1000, 2001), None);
        assert_eq!(pace.estimate(225, 1050, 1951), None);
        assert_eq!(pace.estimate(250, 1300, 1701), Some(171));
        assert_eq!(pace.estimate(500, 5000, 1000), None);
    }

    #[test]
    fn recent_pace_replaces_old_bursts_and_handles_large_bars() {
        let mut pace = Pace::default();
        for t in 0..=600 {
            pace.estimate(t, 100000 + 2 * t, 500);
        }
        assert!(pace.samples.len() <= 61);
        assert_eq!(pace.estimate(600, 101200, 500), Some(250));
        assert_eq!(pace.estimate(600, 101200, u64::MAX), Some(1 << 63));
        assert_eq!(pace.estimate(600, 101200, 0), None);
        assert_eq!(Pace::default().estimate(45, 0, 500), None);
    }
}
