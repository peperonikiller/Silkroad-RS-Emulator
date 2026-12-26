//! Items that end abnormal states of their user: Universal Pills (3/3/2/6),
//! Purification Pills (3/3/2/1) and the potions that do both (3/3/2/9).
//! Curing skills follow the same rule. docs/systems/cures.md has the evidence. The states of a pet are in
//! `companions::health`.
use rand::RngExt;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::TypeId;
use silkroad_game_base::{BadStatusState, BadStatusType};

/// The states with a strength of their own, in the order in which a Universal
/// Pill lists its points. They are bits 0 to 5 of the status mask.
pub(crate) const BY_POINTS: [BadStatusType; 6] = [
    BadStatusType::Freezing,
    BadStatusType::Frostbite,
    BadStatusType::Burn,
    BadStatusType::ElectricShock,
    BadStatusType::Poison,
    BadStatusType::Zombie,
];

/// What one item or skill can end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cure {
    /// The highest strength of each state in `BY_POINTS`. All of them end.
    points: [i32; 6],
    /// `count` random states out of this mask end, up to this level.
    mask: u32,
    level: i32,
    count: usize,
    /// The chance of each of them.
    percent: u32,
}

const NOTHING: Cure = Cure { points: [0; 6], mask: 0, level: 0, count: 1, percent: 100 };

fn listed_points(mask: u32, points: i32) -> [i32; 6] {
    BY_POINTS.map(|kind| if mask & kind.bit() != 0 { points } else { 0 })
}

impl Cure {
    /// None for every other item, and for a record without usable numbers.
    pub fn of(item: &RefItemData) -> Option<Self> {
        let value = |index: usize| *item.params.iter().chain(&item.extra_params).nth(index).unwrap_or(&-1) as i32;
        let mask = |index| value(index).max(0) as u32;
        match item.common.type_id {
            TypeId(3, 3, 2, 6) => Cure { points: std::array::from_fn(value), ..NOTHING },
            TypeId(3, 3, 2, 1) => Cure { mask: mask(0), level: value(1), ..NOTHING },
            TypeId(3, 3, 2, 9) => {
                Cure { points: listed_points(mask(0), value(1)), mask: mask(2), level: value(3), ..NOTHING }
            },
            _ => return None,
        }
        .usable()
    }

    /// `curt` has the points, `curl` the mask with its chance and level, and
    /// `rcur` the count. The potions with both effects list the same numbers.
    pub fn of_skill(skill: &RefSkillData) -> Option<Self> {
        let number = |value: u32| i32::try_from(value).unwrap_or(0);
        // Socket stones have no `rcur`. Every state of their mask has its chance.
        let mut cure = Cure { count: usize::MAX, ..NOTHING };
        for param in &skill.params {
            let SkillParam::Extension { tag, values } = param else { continue };
            match (tag.as_str(), values.as_slice()) {
                ("curt", &[mask, points]) => cure.points = listed_points(mask, number(points)),
                ("curl", &[mask, percent, level]) => (cure.mask, cure.percent, cure.level) = (mask, percent, number(level)),
                ("rcur", &[count]) => cure.count = count as usize,
                _ => {},
            }
        }
        cure.usable()
    }

    fn usable(self) -> Option<Self> {
        (self.points.iter().any(|&points| points > 0) || (self.mask != 0 && self.level > 0)).then_some(self)
    }

    /// The states that end now. Nothing if there would be no effect.
    pub fn ending(&self, states: &BadStatusState) -> Vec<BadStatusType> {
        let mut rng = rand::rng();
        let mut ending = ended_by_points(states, &self.points);
        let mut weak: Vec<_> = states
            .active()
            .filter(|(kind, level)| self.mask & kind.bit() != 0 && i32::from(*level) <= self.level)
            .map(|(kind, _)| kind)
            .filter(|kind| !ending.contains(kind))
            .collect();
        while weak.len() > self.count {
            weak.swap_remove(rng.random_range(0..weak.len()));
        }
        weak.retain(|_| rng.random_range(0..100) < self.percent);
        ending.extend(weak);
        ending
    }
}

/// `nmf` is only in the skills of the Socket Stones of Liberation. They end stun
/// and sleep of their user, so these states do not keep them from use.
pub(crate) fn usable_while_blocked(skill: &RefSkillData) -> bool {
    skill.params.iter().any(|param| matches!(param, SkillParam::Extension { tag, .. } if tag == "nmf"))
}

/// Every state in `BY_POINTS` that is not stronger than its points.
pub(crate) fn ended_by_points(states: &BadStatusState, points: &[i32; 6]) -> Vec<BadStatusType> {
    let weak = |kind, points| states.active().any(|(active, level)| active == kind && i32::from(level) <= points);
    BY_POINTS.into_iter().zip(points).filter(|&(kind, &points)| weak(kind, points)).map(|(kind, _)| kind).collect()
}

#[cfg(test)]
#[path = "cures_tests.rs"]
mod tests;
