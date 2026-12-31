use super::LootRandom;
use silkroad_data::common::RefOrigin;
use silkroad_data::itemdata::RefItemData;
use silkroad_definitions::rarity::EntityRarityType;

/// Whose equipment drops where. Places without an entry drop both kinds.
#[derive(Default)]
pub(crate) struct AreaEquipment {
    pub(crate) names: std::collections::HashMap<String, RefOrigin>,
    pub(crate) regions: std::collections::HashMap<u16, RefOrigin>,
}

/// Pre-resolved execution plan for a single monster species.
pub(crate) struct CompiledMonsterPlan {
    pub(crate) monster_level: u8,
    pub(crate) rewards: Vec<ExtraReward>,
    /// Resolved gold amount range for the monster's level, when any executed
    /// profile can generate gold.
    pub(crate) gold_range: Option<(u32, u32)>,
    /// Executed in order; either the base profile followed by an added
    /// profile, or a lone replacing profile.
    pub(crate) profiles: Vec<CompiledProfile>,
    /// Only for Uniques, and only used when no other monster summoned them.
    pub(crate) unique: Option<UniqueLoot>,
}

pub(crate) struct UniqueLoot {
    /// The ordinary profiles without the pools that `drops` replaces.
    pub(crate) profiles: Vec<CompiledProfile>,
    pub(crate) drops: std::sync::Arc<CompiledProfile>,
    pub(crate) bonuses: std::sync::Arc<[(u64, CompiledProfile)]>,
}

#[derive(Clone)]
pub(crate) struct CompiledProfile {
    pub(crate) rolls: Vec<CompiledRoll>,
}

#[derive(Clone)]
pub(crate) struct CompiledRoll {
    pub(crate) pool: CompiledPool,
    pub(crate) attempts: u32,
    pub(crate) chance: f64,
}

#[derive(Clone)]
pub(crate) struct CompiledPool {
    pub(crate) entries: Vec<CompiledGenerator>,
    /// Cumulative entry weights for weighted selection.
    pub(crate) cumulative_weights: Vec<u64>,
    pub(crate) total_weight: u64,
}

#[derive(Clone)]
pub(crate) enum CompiledGenerator {
    /// Generates a gold amount from the owning plan's level-dependent range.
    Gold,
    Item {
        reference: &'static RefItemData,
        amount: CompiledDistribution<u16>,
    },
    Equipment(EquipmentCandidates),
    AssignedEquipment(&'static RefItemData),
}

impl CompiledMonsterPlan {
    pub(crate) fn reserved_drops(&self) -> usize {
        let rewards: usize = self.rewards.iter().map(|r| usize::from(r.max) * r.profile.rolls.len()).sum();
        let unique = self.unique.iter().flat_map(|unique| &unique.drops.rolls).map(|roll| roll.attempts as usize);
        unique.fold(rewards, usize::saturating_add)
    }
}

pub(crate) struct ExtraReward {
    pub(crate) profile: std::sync::Arc<CompiledProfile>,
    pub(crate) min: u8,
    pub(crate) max: u8,
}

/// Immutable, shared by every monster using the same selector.
#[derive(Clone)]
pub(crate) struct EquipmentCandidates {
    pub(crate) by_class: std::sync::Arc<std::collections::HashMap<u8, Vec<&'static RefItemData>>>,
    pub(crate) upgrade: CompiledDistribution<u8>,
}

#[derive(Clone)]
pub(crate) enum CompiledDistribution<T: Copy> {
    Fixed(T),
    Uniform { min: T, max: T },
    Weighted { cumulative: Vec<(u64, T)>, total: u64 },
}

impl<T> CompiledDistribution<T>
where
    T: Copy + Ord + Into<u64> + TryFrom<u64>,
    <T as TryFrom<u64>>::Error: std::fmt::Debug,
{
    pub(crate) fn sample(&self, rng: &mut impl LootRandom) -> T {
        match self {
            CompiledDistribution::Fixed(value) => *value,
            CompiledDistribution::Uniform { min, max } => {
                let (min, max) = (*min, *max);
                // T is a small integer type in practice; sample through u64.
                let drawn = rng.below(max.into() - min.into() + 1);
                let value = min.into() + drawn;
                T::try_from(value).expect("sampled value within distribution bounds")
            },
            CompiledDistribution::Weighted { cumulative, total } => {
                let drawn = rng.below(*total);
                let index = cumulative.partition_point(|(threshold, _)| *threshold <= drawn);
                cumulative[index].1
            },
        }
    }
}

#[derive(Clone)]
pub(crate) struct CompiledModifier {
    pub(crate) attempts_multiplier: u32,
    pub(crate) chance_multiplier: f64,
    pub(crate) gold_amount_multiplier: f64,
    pub(crate) stack_amount_multiplier: f64,
    pub(crate) equipment_upgrade_bonus: CompiledDistribution<u8>,
}

#[derive(Default)]
pub(crate) struct CompiledModifiers {
    pub(crate) rarity: Vec<(EntityRarityType, CompiledModifier)>,
    pub(crate) party: Option<CompiledModifier>,
}

impl CompiledModifiers {
    pub(crate) fn for_kind(&self, kind: EntityRarityType) -> Option<&CompiledModifier> {
        self.rarity
            .iter()
            .find(|(candidate, _)| *candidate == kind)
            .map(|(_, modifier)| modifier)
    }

    pub(crate) fn party(&self) -> Option<&CompiledModifier> {
        self.party.as_ref()
    }
}

/// Upper bounds of the combined modifier effects any single death could
/// observe, used for the output-limit validation.
#[derive(Clone, Copy)]
pub(crate) struct WorstCaseFactors {
    pub(crate) attempts_multiplier: u64,
    pub(crate) chance_multiplier: f64,
    pub(crate) stack_amount_multiplier: f64,
}

impl WorstCaseFactors {
    pub(crate) fn from_modifiers(modifiers: &CompiledModifiers) -> Self {
        let mut worst = Self {
            attempts_multiplier: 1,
            chance_multiplier: 1.0,
            stack_amount_multiplier: 1.0,
        };

        let mut apply = |modifier: &CompiledModifier| {
            worst.attempts_multiplier *= u64::from(modifier.attempts_multiplier);
            worst.chance_multiplier *= modifier.chance_multiplier;
            worst.stack_amount_multiplier *= modifier.stack_amount_multiplier;
        };

        if let Some(kind_modifier) = modifiers.rarity.iter().map(|(_, modifier)| modifier).max_by(|a, b| {
            a.attempts_multiplier
                .cmp(&b.attempts_multiplier)
                .then(a.chance_multiplier.total_cmp(&b.chance_multiplier))
        }) {
            apply(kind_modifier);
        }

        if let Some(party) = modifiers.party() {
            apply(party);
        }

        worst
    }
}

// Local class weights by monster level. Each occupied class has one
// ticket within a degree. Border encounters split equally across degrees.
// The pack has only class 31 for 11D, including Nova.
fn world_classes(level: u8) -> &'static [(u8, u32)] {
    match level {
        0..=7 => &[(1, 1), (2, 1), (3, 1)],
        8..=15 => &[(4, 1), (5, 1), (6, 1)],
        16..=23 => &[(7, 1), (8, 1), (9, 1)],
        24 => &[(7, 1), (8, 1), (9, 1), (10, 1), (11, 1), (12, 1)],
        25..=31 => &[(10, 1), (11, 1), (12, 1)],
        32..=41 => &[(13, 1), (14, 1), (15, 1)],
        42..=51 => &[(16, 1), (17, 1), (18, 1)],
        52..=63 => &[(19, 1), (20, 1), (21, 1)],
        64..=75 => &[(22, 1), (23, 1), (24, 1)],
        76..=89 => &[(25, 1), (26, 1), (27, 1)],
        90..=99 => &[(28, 1), (29, 1), (30, 1)],
        100 => &[(28, 1), (29, 1), (30, 1), (31, 3), (32, 1), (33, 1)],
        _ => &[(31, 1), (32, 1), (33, 1)],
    }
}

impl EquipmentCandidates {
    fn buckets(&self, level: u8) -> impl Iterator<Item = (u64, &[&'static RefItemData])> {
        world_classes(level).iter().filter_map(|&(class, weight)| {
            self.by_class
                .get(&class)
                .map(|items| (u64::from(weight), items.as_slice()))
        })
    }

    pub(crate) fn has_match(&self, level: u8) -> bool {
        self.buckets(level).next().is_some()
    }

    pub(crate) fn sample_upgrade(&self, rng: &mut impl LootRandom) -> u8 {
        self.upgrade.sample(rng)
    }

    /// `people` limits the choice to the equipment of one people. Equipment of both stays.
    pub(crate) fn select(
        &self,
        level: u8,
        people: Option<RefOrigin>,
        rng: &mut impl LootRandom,
    ) -> Option<&'static RefItemData> {
        let fits = |item: &RefItemData| {
            people.is_none_or(|people| item.common.country == people || item.common.country == RefOrigin::General)
        };
        let buckets: Vec<_> = self
            .buckets(level)
            .map(|(weight, items)| (weight, items, items.iter().filter(|item| fits(item)).count()))
            .filter(|&(_, _, count)| count > 0)
            .collect();
        let total = buckets.iter().map(|(weight, ..)| weight).sum();
        if total == 0 {
            return None;
        }
        let mut ticket = rng.below(total);
        for (weight, items, count) in buckets {
            if ticket < weight {
                return items.iter().filter(|item| fits(item)).nth(rng.below(count as u64) as usize).copied();
            }
            ticket -= weight;
        }
        None
    }
}

#[test]
fn jupiter_field_gear_stays_at_degree_eleven_through_the_level_cap() {
    let file: crate::definition::LootFileV1 =
        ron::from_str(include_str!("../../../../configs/loot/level-tokens.ron")).unwrap();
    for level in 101..=140 {
        let band = file
            .level_assignments
            .iter()
            .find(|a| (a.levels.min..=a.levels.max).contains(&level))
            .unwrap_or_else(|| panic!("no field profile at level {level}"));
        let profile = file.profiles.iter().find(|p| p.name == band.profile).unwrap();
        assert!(
            profile.rolls.iter().any(|r| r.pool == "equipment-general" && r.attempts > 0 && r.chance > 0.0),
            "no equipment roll at level {level}"
        );
        let classes = world_classes(level);
        assert!(classes.iter().any(|&(class, weight)| class == 31 && weight > 0));
        assert!(classes.iter().all(|&(class, _)| (31..=33).contains(&class)));
    }
}
