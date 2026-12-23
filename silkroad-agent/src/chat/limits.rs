//! Limits for text that one player can put in front of others.
use std::collections::HashMap;
use std::time::Duration;

/// Longest chat line in UTF-16 units, the unit the clients count in. The Rust
/// client stops at 240 bytes.
pub(super) const CHAT_LIMIT: usize = 255;

/// Allows a short burst and then a steady rate, counted per account so that a
/// reconnect does not reset it.
pub(super) struct Throttle {
    burst: u32,
    interval: Duration,
    // The time at which an account has its full burst back.
    settled: HashMap<i32, Duration>,
}

impl Throttle {
    pub(super) fn new(burst: u32, interval: Duration) -> Self {
        Self {
            burst,
            interval,
            settled: HashMap::new(),
        }
    }

    /// Rejected attempts cost nothing, so a client recovers while still trying.
    pub(super) fn allow(&mut self, account: i32, now: Duration) -> bool {
        self.settled.retain(|_, settled| *settled > now);
        let settled = self.settled.get(&account).copied().unwrap_or(now);
        if settled - now > self.interval * (self.burst - 1) {
            return false;
        }
        self.settled.insert(account, settled + self.interval);
        true
    }
}

/// Unicode has two line breaks that are not control characters.
pub(super) fn breaks_line(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// One line of chat without control characters. A line break could otherwise
/// imitate a message from somebody else. `None` when nothing is left to say or
/// the line is too long.
pub(super) fn chat_line(text: &str) -> Option<String> {
    let line: String = text
        .chars()
        .filter_map(|c| match c {
            c if breaks_line(c) || c == '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    (!line.trim().is_empty() && line.encode_utf16().count() <= CHAT_LIMIT).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bursts_are_limited_per_account_and_recover() {
        let mut throttle = Throttle::new(3, Duration::from_secs(1));
        let start = Duration::from_secs(50);
        assert_eq!((0..10).filter(|_| throttle.allow(1, start)).count(), 3);
        assert!(throttle.allow(2, start), "others are unaffected");
        assert!(!throttle.allow(1, start + Duration::from_millis(900)));
        assert!(throttle.allow(1, start + Duration::from_secs(1)));
        assert!(!throttle.allow(1, start + Duration::from_secs(1)));
        let later = start + Duration::from_secs(60);
        assert_eq!((0..10).filter(|_| throttle.allow(1, later)).count(), 3);
        assert_eq!(throttle.settled.len(), 1, "settled accounts are forgotten");
    }

    #[test]
    fn ordinary_text_in_any_language_is_unchanged() {
        for text in [
            "Hello there!",
            "Grüße, ça va? ¡Olé!",
            "안녕하세요",
            "你好,世界",
            "Привет",
            "مرحبا بكم\u{200f}",
            "สวัสดี",
            "नमस्ते",
            "👩‍👩‍👧 ok",
            ".tp 10 20",
        ] {
            assert_eq!(chat_line(text).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_message_cannot_span_lines_or_hide_controls() {
        assert_eq!(
            chat_line("hi\r\nAlice: send gold\u{2028}Bob: ok").as_deref(),
            Some("hi  Alice: send gold Bob: ok")
        );
        assert_eq!(chat_line("a\0b\u{1b}[31m\u{7f}c\td").as_deref(), Some("ab[31mc d"));
        for empty in ["", "   ", "\r\n", "\0\u{7}"] {
            assert_eq!(chat_line(empty), None);
        }
    }

    #[test]
    fn length_counts_utf16_units() {
        assert!(chat_line(&"가".repeat(CHAT_LIMIT)).is_some());
        assert!(chat_line(&"가".repeat(CHAT_LIMIT + 1)).is_none());
        assert!(chat_line(&"😀".repeat(CHAT_LIMIT / 2 + 1)).is_none());
    }
}
