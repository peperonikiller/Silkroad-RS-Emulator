//! Items that end abnormal states of their user: Universal Pills (3/3/2/6),
//! Purification Pills (3/3/2/1) and the potions that do both (3/3/2/9).
//! docs/systems/cures.md has the evidence. The states of a pet are in
//! `companions::health`.
use rand::RngExt;
use silkroad_data::itemdata::RefItemData;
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

/// What one item can end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cure {
    /// The highest strength of each state in `BY_POINTS`. All of them end.
    points: [i32; 6],
    /// One random state out of this mask ends, up to this level.
    mask: u32,
    level: i32,
}

impl Cure {
    /// None for every other item, and for a record without usable numbers.
    pub fn of(item: &RefItemData) -> Option<Self> {
        let value = |index: usize| *item.params.iter().chain(&item.extra_params).nth(index).unwrap_or(&-1) as i32;
        let none = Cure { points: [0; 6], mask: 0, level: 0 };
        let one = |mask, level| Cure { mask: value(mask).max(0) as u32, level: value(level), ..none };
        let cure = match item.common.type_id {
            TypeId(3, 3, 2, 6) => Cure { points: std::array::from_fn(value), ..none },
            TypeId(3, 3, 2, 1) => one(0, 1),
            TypeId(3, 3, 2, 9) => {
                let listed = value(0).max(0) as u32;
                let points = BY_POINTS.map(|kind| if listed & kind.bit() != 0 { value(1) } else { 0 });
                Cure { points, ..one(2, 3) }
            },
            _ => return None,
        };
        (cure.points.iter().any(|&points| points > 0) || (cure.mask != 0 && cure.level > 0)).then_some(cure)
    }

    /// The states that end now. Nothing if the item would have no effect.
    pub fn ending(&self, states: &BadStatusState) -> Vec<BadStatusType> {
        let mut ending = ended_by_points(states, &self.points);
        let weak: Vec<_> = states
            .active()
            .filter(|(kind, level)| self.mask & kind.bit() != 0 && i32::from(*level) <= self.level)
            .map(|(kind, _)| kind)
            .filter(|kind| !ending.contains(kind))
            .collect();
        if !weak.is_empty() {
            ending.push(weak[rand::rng().random_range(0..weak.len())]);
        }
        ending
    }
}

/// Every state in `BY_POINTS` that is not stronger than its points.
pub(crate) fn ended_by_points(states: &BadStatusState, points: &[i32; 6]) -> Vec<BadStatusType> {
    let weak = |kind, points| states.active().any(|(active, level)| active == kind && i32::from(level) <= points);
    BY_POINTS.into_iter().zip(points).filter(|&(kind, &points)| weak(kind, points)).map(|(kind, _)| kind).collect()
}

#[cfg(test)]
#[path = "cures_tests.rs"]
mod tests;
