//! Job experience. The client data has the experience of every level and the
//! rank that a level asks for. How much a sale is worth is a local choice.
use super::{Career, Tables, TABLES};
use silkroad_protocol::jobs::JobProgress;

/// Experience for one collected item of the job quests, by the first level of
/// the monsters that drop it. The quest texts of the client name these amounts.
const PER_ITEM: [(u8, u64); 12] = [
    (1, 160),
    (10, 380),
    (20, 670),
    (30, 1_200),
    (40, 1_680),
    (50, 2_500),
    (60, 3_530),
    (70, 4_600),
    (80, 6_100),
    (90, 8_320),
    (100, 11_040),
    (111, 150_800),
];
/// Local choice: this many units of goods count like one collected item.
const UNITS_PER_ITEM: u64 = 10;

/// What a career was before and is after a sale. Stored with the sale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gain {
    pub before: (u8, u64),
    pub after: (u8, u64),
}

/// The experience for goods that were brought to a buyer.
fn worth(level: u8, units: u16) -> u64 {
    let per_item = PER_ITEM.iter().rev().find(|(from, _)| level >= *from).map_or(0, |(_, exp)| *exp);
    per_item * u64::from(units) / UNITS_PER_ITEM
}

/// The career after a sale. None if it stays the same.
pub(crate) fn for_goods(career: &Career, units: u16, character_level: u8, stolen: bool) -> Option<Gain> {
    TABLES.get()?.grow(career, sale_exp(career.level, units, stolen), character_level)
}

// Local rates. Only completed sales at the stolen goods buyer get the premium.
fn sale_exp(level: u8, units: u16, stolen: bool) -> u64 {
    worth(level, units) * if stolen { 2 } else { 1 }
}

#[test]
fn fence_pays_double_job_experience_for_the_same_stack() {
    assert_eq!(sale_exp(1, 10, false), 160);
    assert_eq!(sale_exp(1, 10, true), 320);
    assert_eq!(sale_exp(60, 10, true), 7_060);
    assert_eq!(sale_exp(1, 0, true), 0);
}

/// The career after a job quest. None if it stays the same.
pub(crate) fn for_quest(
    career: &Career, exp: u64, character_level: u8,
) -> Option<silkroad_agent_persistence::QuestJobGain> {
    let Gain { before, after } = TABLES.get()?.grow(career, exp, character_level)?;
    Some(silkroad_agent_persistence::QuestJobGain { before, after })
}

impl Tables {
    /// The client has no way to show experience beyond a level that cannot be
    /// left, so it stops one point below.
    pub(super) fn grow(&self, career: &Career, gain: u64, character_level: u8) -> Option<Gain> {
        let before = (career.level, career.exp);
        let (mut level, mut exp) = (career.level, career.exp.saturating_add(gain));
        while let Some(&need) = level.checked_sub(1).and_then(|index| self.needs.get(usize::from(index))) {
            if exp < need {
                break;
            }
            // Without the promotion there is no further level, and the job
            // level never passes the level of the character.
            let promoted = self.ranks[usize::from(level) - 1] <= career.rank;
            let last = usize::from(level) >= self.needs.len();
            if !promoted || last || level >= character_level {
                // A stored value is never lowered.
                let kept = if level == career.level { career.exp } else { 0 };
                exp = need.saturating_sub(1).max(kept);
                break;
            }
            exp -= need;
            level += 1;
        }
        let after = (level, exp);
        (after != before).then_some(Gain { before, after })
    }
}

impl Career {
    /// Take over a stored gain.
    pub(crate) fn grown(&mut self, gain: Gain) -> JobProgress {
        (self.level, self.exp) = gain.after;
        JobProgress::new(self.level, self.exp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> Tables {
        // Level 3 asks for the first promotion.
        Tables::parse("1\t10\t0\n2\t20\t0\n3\t30\t1\n4\t40\t1\n5\t50\t1", "")
    }

    fn career(level: u8, exp: u64, rank: u8) -> Career {
        Career { level, exp, rank, ..Career::default() }
    }

    #[test]
    fn experience_carries_over_and_stops_at_every_limit() {
        let tables = tables();
        let grow = |career: Career, gain, limit| tables.grow(&career, gain, limit).map(|gain| gain.after);
        assert_eq!(grow(career(1, 0, 0), 9, 100), Some((1, 9)));
        assert_eq!(grow(career(1, 9, 0), 1, 100), Some((2, 0)));
        assert_eq!(grow(career(1, 0, 0), 35, 100), Some((3, 5)));
        assert_eq!(grow(career(1, 0, 0), 0, 100), None);
        // The promotion is missing.
        assert_eq!(grow(career(1, 0, 0), 1_000, 100), Some((3, 29)));
        assert_eq!(grow(career(3, 29, 0), 1_000, 100), None);
        assert_eq!(grow(career(3, 29, 1), 1, 100), Some((4, 0)));
        // The level of the character and the end of the table.
        assert_eq!(grow(career(1, 0, 0), 1_000, 2), Some((2, 19)));
        assert_eq!(grow(career(3, 0, 1), u64::MAX, 100), Some((5, 49)));
        assert_eq!(grow(career(5, 49, 1), 7, 100), None);
        assert_eq!(grow(career(3, 30, 0), 7, 100), None);
    }

    #[test]
    fn a_sale_in_parts_is_never_worth_more() {
        assert_eq!(worth(1, 40), 640);
        assert_eq!(worth(1, 1) * 40, 640);
        assert_eq!((worth(9, 10), worth(10, 10), worth(110, 10), worth(140, 10)), (160, 380, 11_040, 150_800));
        assert!((1..=140).all(|level| worth(level, 0) == 0 && worth(level, 7) + worth(level, 3) <= worth(level, 10)));
    }
}
