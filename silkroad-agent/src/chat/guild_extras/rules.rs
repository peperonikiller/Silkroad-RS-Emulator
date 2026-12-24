//! Error codes from the client's guild table 4Cxx, limits and text checks.
use crate::chat::limits::breaks_line;
use silkroad_protocol::guild_extras::Notice;

pub(in crate::chat) const BUSY: u16 = 0x4c06;
pub(super) const DEAD: u16 = 0x4c07;
pub(super) const REFUSED: u16 = 0x4c16;
pub(in crate::chat) const NOT_DONE: u16 = 0x4c1b;
pub(super) const NO_MEMBER: u16 = 0x4c1d;
pub(in crate::chat) const DENIED: u16 = 0x4c1e;
pub(super) const LEVEL_FULL: u16 = 0x4c21;
pub(super) const NO_TITLE: u16 = 0x4c22;
pub(super) const NO_NOTICE: u16 = 0x4c23;
pub(super) const TARGET_DENIED: u16 = 0x4c24;
pub(in crate::chat) const NO_GUILD: u16 = 0x4c25;
pub(super) const OWN_GUILD: u16 = 0x4c26;
pub(super) const ALLIED_ALREADY: u16 = 0x4c27;
pub(super) const TARGET_ALLIED: u16 = 0x4c28;
pub(super) const ALLIANCE_FULL: u16 = 0x4c29;
pub(super) const FOUNDER_LEVEL: u16 = 0x4c2a;
pub(super) const JOINER_LEVEL: u16 = 0x4c2b;
pub(super) const FEW_GOLD: u16 = 0x4c31;
pub(super) const FEW_POINTS: u16 = 0x4c32;
pub(super) const NO_ELECTION: u16 = 0x4c33;
pub(in crate::chat) const HOSTILE: u16 = 0x4c3a;
pub(super) const BAD_LETTERS: u16 = 0x4c4d;
pub(super) const ROLE_OF_MASTER: u16 = 0x4c58;
pub(super) const ROLE_TAKEN: u16 = 0x4c59;
pub(super) const HAS_ROLE: u16 = 0x4c5a;
pub(super) const NO_FORTRESS: u16 = 0x4c5b;
pub(super) const NO_ROLE: u16 = 0x4c5c;
pub(in crate::chat) const TOO_FAR: u16 = 0x4c60;

/// The client enables the title button from this guild level.
pub(super) const TITLE_LEVEL: u8 = 4;
/// Local choices. The client has texts for these limits but no numbers.
pub(super) const ALLIANCE_LEVEL: u8 = 2;
pub(super) const MAX_ALLIED_GUILDS: usize = 8;
pub(super) const MAX_POINTS: i32 = 1_000_000_000;
pub(super) const TITLE_LIMIT: usize = 12;
pub(super) const NOTICE_TITLE_LIMIT: usize = 64;
/// The client window holds 1023 UTF-16 units.
pub(super) const NOTICE_LIMIT: usize = 1023;

/// The notice keeps its line breaks. Other control characters are refused.
pub(super) fn check_notice(notice: &Notice) -> Result<(), u16> {
    let units = |text: &str| text.encode_utf16().count();
    if notice.title.trim().is_empty() || units(&notice.title) > NOTICE_TITLE_LIMIT {
        return Err(NO_TITLE);
    }
    if notice.text.trim().is_empty() || units(&notice.text) > NOTICE_LIMIT {
        return Err(NO_NOTICE);
    }
    if notice.title.chars().any(|c| c.is_control() || breaks_line(c))
        || notice.text.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err(NOT_DONE);
    }
    Ok(())
}

/// How many members can have a role and whether it needs a fortress. `None` for
/// a number that the client has no name for.
pub(super) fn role_rules(role: u8) -> Option<(i64, bool)> {
    use silkroad_protocol::guild_war::role;
    match role {
        role::COMMANDER => Some((1, false)),
        role::DEPUTY => Some((4, false)),
        role::ENGINEER => Some((3, false)),
        role::BATTLE | role::PRODUCTION | role::TRAINING => Some((1, true)),
        _ => None,
    }
}

/// An empty title removes the old one.
pub(super) fn check_title(title: &str) -> Result<(), u16> {
    if title.len() <= TITLE_LIMIT && title.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err(BAD_LETTERS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_bounded_and_have_no_hidden_controls() {
        let check = |title: &str, text: &str| check_notice(&Notice { title: title.into(), text: text.into() });
        assert_eq!(check("War", "Tonight\r\n8 pm"), Ok(()));
        assert_eq!(check(" ", "x"), Err(NO_TITLE));
        assert_eq!(check("x", "\n"), Err(NO_NOTICE));
        assert_eq!(check("x", &"가".repeat(NOTICE_LIMIT)), Ok(()));
        assert_eq!(check("x", &"가".repeat(NOTICE_LIMIT + 1)), Err(NO_NOTICE));
        assert_eq!(check(&"x".repeat(NOTICE_TITLE_LIMIT + 1), "x"), Err(NO_TITLE));
        // PostgreSQL text cannot hold a zero.
        assert_eq!(check("x", "a\0b"), Err(NOT_DONE));
        assert_eq!(check("a\nb", "x"), Err(NOT_DONE));
    }

    #[test]
    fn titles_are_short_and_plain() {
        for good in ["", "Ace", "Officer12345"] {
            assert_eq!(check_title(good), Ok(()));
        }
        for bad in ["Officer123456", "a b", "a%s", "Löwe", "a\0"] {
            assert_eq!(check_title(bad), Err(BAD_LETTERS));
        }
    }
}
