//! Bounded in-memory limits for guessing passwords, passcodes and session tokens.
use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

/// Upper bound for the keys one limiter remembers. Callers choose keys that a
/// stranger can influence, such as account names, so the map must not grow freely.
const MAX_KEYS: usize = 8192;

struct Attempts {
    count: u32,
    /// End of the counting window, or of the penalty once the limit is reached.
    expires: Instant,
}

/// Counts attempts per key. Attempts are counted before they are checked, so
/// parallel guesses cannot pass the limit together. Take back the ones that
/// turned out to be correct with [`refund`](Self::refund) or [`clear`](Self::clear).
pub struct AttemptLimiter<K> {
    max: u32,
    window: Duration,
    penalty: Duration,
    entries: HashMap<K, Attempts>,
}

impl<K: Eq + Hash + Clone> AttemptLimiter<K> {
    pub fn new(max: u32, window: Duration, penalty: Duration) -> Self {
        Self {
            max: max.max(1),
            window,
            penalty,
            entries: HashMap::new(),
        }
    }

    /// Counts one attempt and returns the current number, or `None` when the key
    /// has used all of its attempts and has to wait.
    pub fn begin(&mut self, key: &K, now: Instant) -> Option<u32> {
        if self.entries.get(key).is_some_and(|entry| entry.expires <= now) {
            self.entries.remove(key);
        }
        if !self.entries.contains_key(key) {
            self.make_room(now);
        }
        let entry = self.entries.entry(key.clone()).or_insert(Attempts {
            count: 0,
            expires: now + self.window,
        });
        if entry.count >= self.max {
            return None;
        }
        entry.count += 1;
        if entry.count == self.max {
            entry.expires = now + self.penalty;
        }
        Some(entry.count)
    }

    /// Takes back one counted attempt that was not a wrong guess.
    pub fn refund(&mut self, key: &K, now: Instant) {
        let Some(entry) = self.entries.get_mut(key) else {
            return;
        };
        if entry.count == self.max {
            entry.expires = now + self.window;
        }
        entry.count -= 1;
        if entry.count == 0 {
            self.entries.remove(key);
        }
    }

    /// Forgets all attempts of a key.
    pub fn clear(&mut self, key: &K) {
        self.entries.remove(key);
    }

    fn make_room(&mut self, now: Instant) {
        if self.entries.len() < MAX_KEYS {
            return;
        }
        self.entries.retain(|_, entry| entry.expires > now);
        if self.entries.len() < MAX_KEYS {
            return;
        }
        // Prefer to forget a key that is not serving a penalty.
        let oldest = self
            .entries
            .iter()
            .min_by_key(|(_, entry)| (entry.count >= self.max, entry.expires))
            .map(|(key, _)| key.clone());
        if let Some(key) = oldest {
            self.entries.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Duration = Duration::from_secs(60);
    const PENALTY: Duration = Duration::from_secs(600);

    #[test]
    fn limit_blocks_until_the_penalty_ends() {
        let mut limiter = AttemptLimiter::new(3, WINDOW, PENALTY);
        let start = Instant::now();
        assert_eq!(limiter.begin(&"a", start), Some(1));
        assert_eq!(limiter.begin(&"a", start), Some(2));
        assert_eq!(limiter.begin(&"a", start), Some(3));
        assert_eq!(limiter.begin(&"a", start), None);
        assert_eq!(limiter.begin(&"a", start + WINDOW), None);
        assert_eq!(limiter.begin(&"b", start), Some(1));
        assert_eq!(limiter.begin(&"a", start + PENALTY), Some(1));
    }

    #[test]
    fn slow_attempts_expire_with_the_window() {
        let mut limiter = AttemptLimiter::new(2, WINDOW, PENALTY);
        let start = Instant::now();
        assert_eq!(limiter.begin(&"a", start), Some(1));
        assert_eq!(limiter.begin(&"a", start + WINDOW), Some(1));
    }

    #[test]
    fn correct_attempts_are_not_held_against_the_key() {
        let mut limiter = AttemptLimiter::new(2, WINDOW, PENALTY);
        let now = Instant::now();
        for _ in 0..10 {
            assert_eq!(limiter.begin(&"a", now), Some(1));
            limiter.refund(&"a", now);
        }
        assert!(limiter.entries.is_empty());
        limiter.begin(&"a", now);
        limiter.begin(&"a", now);
        limiter.refund(&"a", now);
        // The refunded attempt had started the penalty. That must be undone too.
        assert_eq!(limiter.begin(&"a", now + WINDOW), Some(1));
        limiter.begin(&"a", now + WINDOW);
        limiter.clear(&"a");
        assert_eq!(limiter.begin(&"a", now + WINDOW), Some(1));
    }

    #[test]
    fn memory_is_bounded_and_blocked_keys_are_kept() {
        let mut limiter = AttemptLimiter::new(2, WINDOW, WINDOW);
        let now = Instant::now();
        limiter.begin(&usize::MAX, now);
        limiter.begin(&usize::MAX, now);
        for key in 0..MAX_KEYS + 50 {
            limiter.begin(&key, now);
        }
        assert_eq!(limiter.entries.len(), MAX_KEYS);
        assert_eq!(limiter.begin(&usize::MAX, now), None);
    }
}
