use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);
const LINES_PER_WINDOW: u32 = 10;

/// Keeps input that a client controls from flooding the log.
#[derive(Default)]
pub struct LogLimit {
    window: Option<Instant>,
    lines: u32,
    suppressed: u64,
}

impl LogLimit {
    /// Returns the number of lines left out since the last one, or `None` when
    /// this one should be left out as well.
    pub fn permit(&mut self, now: Instant) -> Option<u64> {
        if self
            .window
            .is_none_or(|start| now.saturating_duration_since(start) >= WINDOW)
        {
            self.window = Some(now);
            self.lines = 0;
        }
        if self.lines == LINES_PER_WINDOW {
            self.suppressed += 1;
            return None;
        }
        self.lines += 1;
        Some(std::mem::take(&mut self.suppressed))
    }
}

#[cfg(test)]
#[test]
fn a_flood_is_counted_instead_of_logged() {
    let mut limit = LogLimit::default();
    let start = Instant::now();
    assert_eq!((0..1000).filter(|_| limit.permit(start).is_some()).count(), 10);
    assert_eq!(limit.permit(start + WINDOW), Some(990));
    assert_eq!(limit.permit(start + WINDOW), Some(0));
}
