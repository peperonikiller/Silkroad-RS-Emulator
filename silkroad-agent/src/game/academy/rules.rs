//! The numbers come from the client's own guide and messages unless a comment
//! says otherwise.
use silkroad_protocol::academy::{AcademyRole, RECRUIT_APPRENTICES, RECRUIT_ASSISTANTS};

pub(super) const FOUNDING_FEE: u64 = 100_000;
pub(super) const FOUNDING_LEVEL: u8 = 60;
/// Between founding and disbanding, and between disbanding and founding.
pub(super) const FOUNDING_DAYS: i32 = 7;
pub(super) const APPRENTICE_REJOIN_HOURS: i32 = 24;
pub(super) const ASSISTANT_REJOIN_HOURS: i32 = 72;
/// Honor points that an assistant loses by leaving.
pub(super) const ASSISTANT_LEAVING_COST: i32 = 10;
/// The best of the five answers in the evaluation window. The answer is also
/// the number of evaluation points, which is a local choice.
pub(super) const BEST_RATING: u8 = 4;
/// The edit field of the client takes no more.
pub(super) const RECRUIT_TEXT_LIMIT: usize = 50;
/// Local choices, in characters.
pub(super) const TITLE_LIMIT: usize = 64;
pub(super) const BODY_LIMIT: usize = 1000;

pub(super) mod reason {
    pub const LEVEL: u16 = 0x6809;
    pub const GOLD: u16 = 0x680a;
    pub const ASSISTANTS_FULL: u16 = 0x6810;
    pub const DECLINED: u16 = 0x6811;
    pub const OTHER_ACADEMY: u16 = 0x6812;
    pub const FAILED: u16 = 0x6813;
    pub const GRADUATION_LEVEL: u16 = 0x681a;
    pub const JOINING_LOCKED: u16 = 0x681e;
    pub const RECRUITING_LOCKED: u16 = 0x681f;
    pub const BANNING_LOCKED: u16 = 0x6820;
    pub const LEAVING_LOCKED: u16 = 0x6821;
    pub const FORCE_LEVEL: u16 = 0x6822;
    pub const NOT_A_MEMBER: u16 = 0x6824;
    pub const ALREADY_FOUNDED: u16 = 0x6825;
    pub const NOT_LISTED: u16 = 0x6826;
    pub const APPRENTICES_FULL: u16 = 0x6828;
    pub const LISTED_BAN: u16 = 0x6829;
    pub const OTHER_KIND: u16 = 0x682a;
    pub const LISTED_DISBAND: u16 = 0x682f;
}

/// Places besides the guardian.
pub(super) fn places(role: AcademyRole) -> usize {
    match role {
        AcademyRole::Guardian => 1,
        AcademyRole::Assistant => 2,
        AcademyRole::Apprentice => 5,
    }
}

/// By the highest level that the player has reached.
pub(super) fn role_for(level: u8) -> Option<AcademyRole> {
    match level {
        0..=39 => Some(AcademyRole::Apprentice),
        40..=59 => Some(AcademyRole::Assistant),
        _ => None,
    }
}

/// Members graduate from this level on. The guardian can send them away once
/// they are above it.
pub(super) fn graduation_level(role: AcademyRole) -> Option<u8> {
    match role {
        AcademyRole::Guardian => None,
        AcademyRole::Assistant => Some(60),
        AcademyRole::Apprentice => Some(40),
    }
}

pub(super) fn recruited(kind: u8) -> Option<AcademyRole> {
    match kind {
        RECRUIT_APPRENTICES => Some(AcademyRole::Apprentice),
        RECRUIT_ASSISTANTS => Some(AcademyRole::Assistant),
        _ => None,
    }
}

#[test]
fn levels_decide_the_place_and_the_graduation() {
    use AcademyRole::*;
    for (level, role) in [(1, Some(Apprentice)), (39, Some(Apprentice)), (40, Some(Assistant)), (59, Some(Assistant)), (60, None)]
    {
        assert_eq!(role_for(level), role, "level {level}");
    }
    assert_eq!([Guardian, Assistant, Apprentice].map(graduation_level), [None, Some(60), Some(40)]);
    assert_eq!([Guardian, Assistant, Apprentice].map(places).iter().sum::<usize>(), 8);
    assert_eq!([0, 1, 2, 3].map(recruited), [None, Some(Apprentice), Some(Assistant), None]);
}
