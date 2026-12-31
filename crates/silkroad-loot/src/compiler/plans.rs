use super::{CompiledProfileEntry, LootCompiler};
use crate::definition::{AssignmentMode, DefinitionSource, LevelAssignmentDef, LootValidationIssue};
use crate::runtime::{
    CompiledGenerator, CompiledModifiers, CompiledMonsterPlan, CompiledProfile, UniqueLoot, WorstCaseFactors,
    MAX_DROPS_PER_DEATH,
};
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::gold::GoldMap;
use silkroad_definitions::type_id::{ObjectMonster, ObjectType};
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::path::Path;

fn gold_range(gold: &GoldMap, level: u8, extend: bool) -> Option<RangeInclusive<u32>> {
    gold.range_for_level(level).or_else(|| {
        if !extend || !(141..=190).contains(&level) {
            return None;
        }
        // All 120 pairs twenty levels apart in Gold.csv and 1.696 levelgold.txt
        // differ by (70, 147). Repeat the last cycle only for missing higher rows.
        let cycles = (level - 121) / 20;
        let base = gold.range_for_level(level - 20 * cycles)?;
        if base.is_empty() {
            return Some(base); // Preserve the compiler's reversed-range diagnostic.
        }
        let min = base.start().checked_add(70 * u32::from(cycles))?;
        let max = base.end().checked_add(147 * u32::from(cycles))?;
        Some(min..=max)
    })
}

impl LootCompiler<'_> {
    pub(super) fn validate_level_assignments(&self, issues: &mut Vec<LootValidationIssue>) {
        let profile_names: Vec<&str> = self
            .definitions
            .profiles
            .iter()
            .map(|profile| profile.value.name.as_str())
            .collect();

        let mut sorted: Vec<&LevelAssignmentDef> = self
            .definitions
            .level_assignments
            .iter()
            .map(|named| &named.value)
            .collect();
        sorted.sort_by_key(|assignment| assignment.levels.min);

        for window in sorted.windows(2) {
            let (first, second) = (window[0], window[1]);
            if second.levels.min <= first.levels.max {
                issues.push(self.issue(
                    "level assignment",
                    Some(format!("{}..={}", first.levels.min, first.levels.max)),
                    format!(
                        "overlapping level assignment ({}..={})",
                        second.levels.min, second.levels.max
                    ),
                ));
            }
        }

        for named in &self.definitions.level_assignments {
            if named.value.levels.min > named.value.levels.max {
                issues.push(Self::issue_at(
                    named.source.clone(),
                    "level assignment",
                    None,
                    format!(
                        "level range is reversed ({}..={})",
                        named.value.levels.min, named.value.levels.max
                    ),
                ));
            }

            if !profile_names.contains(&named.value.profile.as_str()) {
                issues.push(Self::issue_at(
                    named.source.clone(),
                    "level assignment",
                    None,
                    format!("references unknown profile '{}'", named.value.profile),
                ));
            }
        }
    }

    pub(super) fn validate_monster_assignments(
        &self,
        profiles: &HashMap<String, CompiledProfileEntry>,
        issues: &mut Vec<LootValidationIssue>,
    ) {
        for named in &self.definitions.monster_assignments {
            if self.monsters.find_code(&named.value.monster).is_none() {
                issues.push(Self::issue_at(
                    named.source.clone(),
                    "monster assignment",
                    Some(named.value.monster.clone()),
                    String::from("references an unknown monster code"),
                ));
            }

            if !profiles.contains_key(&named.value.profile) {
                issues.push(Self::issue_at(
                    named.source.clone(),
                    "monster assignment",
                    Some(named.value.monster.clone()),
                    format!("references unknown profile '{}'", named.value.profile),
                ));
            }
        }
    }

    // Resolve independent rewards once, before the world starts. A monster
    // can have both an exact assignment and a level-based material roll.
    fn attach_rewards(
        &self,
        plans: &mut HashMap<u32, CompiledMonsterPlan>,
        profiles: &HashMap<String, CompiledProfileEntry>,
        issues: &mut Vec<LootValidationIssue>,
    ) {
        use super::generators::{as_supported_equipment, equipment_source, EquipmentSource};
        use crate::definition::RewardSource;
        use crate::runtime::ExtraReward;
        use crate::runtime::{CompiledPool, CompiledRoll};
        use silkroad_definitions::rarity::EntityRarityType;
        // One optional roll per named boss, never per piece. No eligible
        // named accessories in 1.696. Do not substitute Egyptian equipment.
        let mut sets: HashMap<_, Vec<_>> = HashMap::new();
        for item in self
            .items
            .iter()
            .filter(|i| matches!(i.common.type_id.2, 5 | 12) && i.common.type_id.1 == 1)
        {
            if let EquipmentSource::Boss(code) = equipment_source(item) {
                if as_supported_equipment(item).is_some() && matches!(item.combat.item_class, 1..=33) {
                    sets.entry(code)
                        .or_default()
                        .push(CompiledGenerator::AssignedEquipment(item));
                }
            }
        }
        for (code, entries) in sets {
            let Some(plan) = self
                .monsters
                .find_code(code)
                .and_then(|m| plans.get_mut(&m.common.ref_id))
            else {
                issues.push(self.issue("boss accessories", Some(code.into()), "unknown boss".into()));
                continue;
            };
            let total_weight = entries.len() as u64;
            let pool = CompiledPool {
                entries,
                total_weight,
                cumulative_weights: (1..=total_weight).collect(),
            };
            let profile = CompiledProfile {
                rolls: vec![CompiledRoll {
                    pool,
                    attempts: 1,
                    chance: 0.10,
                }],
            };
            plan.rewards.push(ExtraReward {
                profile: profile.into(),
                min: 1,
                max: 1,
            });
        }
        let mut seen = std::collections::HashSet::new();
        for entry in &self.definitions.extra_rewards {
            let def = &entry.value;
            let error = |msg: &str| {
                Self::issue_at(
                    entry.source.clone(),
                    "extra reward",
                    Some(def.profile.clone()),
                    msg.to_owned(),
                )
            };
            let Some(profile) = profiles.get(&def.profile) else {
                issues.push(error("unknown reward profile"));
                continue;
            };
            let profile = std::sync::Arc::new(profile.profile.clone());
            if def.copies.min == 0
                || def.copies.min > def.copies.max
                || profile.rolls.iter().any(|r| {
                    r.attempts != 1
                        || r.pool
                            .entries
                            .iter()
                            .any(|g| !matches!(g, CompiledGenerator::Item { .. }))
                })
            {
                issues.push(error("expected positive copy range and single-attempt stackable rolls"));
                continue;
            }
            let mut ids = Vec::new();
            match &def.source {
                RewardSource::Monsters(codes) => {
                    for code in codes {
                        if let Some(m) = self
                            .monsters
                            .find_code(code)
                            .filter(|m| plans.contains_key(&m.common.ref_id))
                        {
                            ids.push(m.common.ref_id);
                        } else {
                            issues.push(error(&format!("unknown reward monster {code}")));
                        }
                    }
                },
                RewardSource::Levels { min, max, unique } => {
                    ids.extend(
                        self.monsters
                            .iter()
                            .filter(|m| {
                                (*min..=*max).contains(&m.level)
                                    && plans.contains_key(&m.common.ref_id)
                                    && !m.common.id.contains("TREASUREBOX")
                                    && !m.common.id.ends_with("_DROP")
                                    && matches!(m.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
                                        == *unique
                            })
                            .map(|m| m.common.ref_id),
                    );
                },
            }
            if ids.is_empty() {
                issues.push(error("no eligible monsters"));
            }
            for id in ids {
                let plan = plans.get_mut(&id).expect("validated reward target");
                if !seen.insert((id, &def.profile)) {
                    issues.push(error(&format!("duplicate reward for {id}")));
                    continue;
                }
                plan.rewards.push(ExtraReward {
                    profile: profile.clone(),
                    min: def.copies.min,
                    max: def.copies.max,
                });
            }
        }
    }

    fn attach_assigned_groups(
        &self,
        plans: &mut HashMap<u32, CompiledMonsterPlan>,
        issues: &mut Vec<LootValidationIssue>,
    ) {
        use super::generators::{as_supported_equipment, is_supported_stackable};
        use crate::runtime::{CompiledDistribution, CompiledPool, CompiledRoll, ExtraReward};
        use silkroad_definitions::TypeId;
        use std::collections::HashSet;

        let mut names = HashSet::new();
        for entry in &self.definitions.assigned_groups {
            let group = &entry.value;
            let error = |message| Self::issue_at(entry.source.clone(), "assigned group", Some(group.name.clone()), message);
            if group.name.is_empty() || !names.insert(&group.name) || group.items.is_empty() || group.targets.is_empty() {
                issues.push(error("empty or duplicate assignment group".into()));
                continue;
            }
            let mut pool = CompiledPool { entries: vec![], total_weight: 0, cumulative_weights: vec![] };
            let mut seen = HashSet::new();
            for (code, weight) in &group.items {
                let Some(item) = self.items.find_code(code).filter(|item| {
                    item.common.service && item.can_drop && item.allows_ground_loot()
                }) else {
                    issues.push(error(format!("unknown or restricted item {code}")));
                    continue;
                };
                if *weight == 0 || !seen.insert(code) {
                    issues.push(error(format!("zero weight or duplicate item {code}")));
                    continue;
                }
                // A fellow's gear uses the equipment payload. Its skill stones stack.
                let kind = item.common.type_id;
                let generator = if as_supported_equipment(item).is_some()
                    || (matches!(kind, TypeId(3, 5, 1..=7, _)) && code.starts_with("ITEM_PET2_EQUIP_"))
                {
                    CompiledGenerator::AssignedEquipment(item)
                } else if item.max_stack_size > 0 && (is_supported_stackable(item)
                    || (matches!(kind, TypeId(3, 3, 16, _)) && code.starts_with("ITEM_PET2_")))
                {
                    CompiledGenerator::Item { reference: item, amount: CompiledDistribution::Fixed(1) }
                } else {
                    issues.push(error(format!("unsupported assigned item {code}")));
                    continue;
                };
                pool.entries.push(generator);
                pool.total_weight += u64::from(*weight);
                pool.cumulative_weights.push(pool.total_weight);
            }
            if pool.entries.len() != group.items.len() {
                continue;
            }
            let mut targets = HashSet::new();
            for (code, chance, min, max) in &group.targets {
                let Some(plan) = self.monsters.find_code(code).and_then(|m| plans.get_mut(&m.common.ref_id)) else {
                    issues.push(error(format!("unknown assigned monster {code}")));
                    continue;
                };
                if !targets.insert(code) || !(0.0..=1.0).contains(chance) || *max == 0 || min > max {
                    issues.push(error(format!("duplicate or invalid target {code}")));
                    continue;
                }
                let roll = CompiledRoll { pool: pool.clone(), attempts: 1, chance: *chance };
                plan.rewards.push(ExtraReward {
                    profile: CompiledProfile { rolls: vec![roll] }.into(),
                    min: *min,
                    max: *max,
                });
            }
        }
    }

    fn unique_drops(
        &self,
        profiles: &HashMap<String, CompiledProfileEntry>,
        issues: &mut Vec<LootValidationIssue>,
    ) -> Option<std::sync::Arc<CompiledProfile>> {
        let named = self.definitions.unique_loot.as_ref()?;
        let def = &named.value;
        let mut error = |reason: String| {
            issues.push(Self::issue_at(named.source.clone(), "unique loot", Some(def.profile.clone()), reason));
        };
        for pool in &def.replaces {
            if !self.definitions.pools.iter().any(|other| other.value.name == *pool) {
                error(format!("replaces unknown pool '{pool}'"));
            }
        }
        let Some(entry) = profiles.get(&def.profile) else {
            error("unknown profile".into());
            return None;
        };
        Some(entry.profile.clone().into())
    }

    /// A profile without the pools that the loot of Uniques replaces. Compiled rolls keep the
    /// order of their definitions. Any roll that failed to compile aborts startup.
    fn without_replaced(&self, name: &str, profile: &CompiledProfile) -> CompiledProfile {
        let replaces = self.definitions.unique_loot.as_ref().map_or(&[][..], |named| &named.value.replaces);
        let rolls = self.definitions.profiles.iter().find(|named| named.value.name == name);
        CompiledProfile {
            rolls: rolls
                .into_iter()
                .flat_map(|named| &named.value.rolls)
                .zip(&profile.rolls)
                .filter(|(def, _)| !replaces.contains(&def.pool))
                .map(|(_, roll)| roll.clone())
                .collect(),
        }
    }

    pub(super) fn build_plans(
        &self,
        default_profile: &str,
        profiles: &HashMap<String, CompiledProfileEntry>,
        modifiers: &CompiledModifiers,
        issues: &mut Vec<LootValidationIssue>,
    ) -> HashMap<u32, CompiledMonsterPlan> {
        let mut plans = HashMap::new();
        let unique_drops = self.unique_drops(profiles, issues);
        let mut bonuses = Vec::new();
        if let Some(named) = &self.definitions.unique_loot {
            for (seconds, name) in &named.value.respawn_bonuses {
                let Some(entry) = profiles.get(name) else {
                    issues.push(Self::issue_at(named.source.clone(), "unique bonus", Some(name.clone()), "unknown profile".into()));
                    continue;
                };
                if *seconds == 0 || bonuses.last().is_some_and(|(prev, _)| prev >= seconds) {
                    issues.push(Self::issue_at(named.source.clone(), "unique bonus", Some(name.clone()),
                        "respawn thresholds must be positive and increasing".into()));
                }
                bonuses.push((*seconds, entry.profile.clone()));
            }
        }
        let bonuses: std::sync::Arc<[(u64, CompiledProfile)]> = bonuses.into();

        for character in self.monsters.iter() {
            if !is_monster(character) {
                continue;
            }

            let level_assignment = self
                .definitions
                .level_assignments
                .iter()
                .find(|named| named.value.levels.min <= character.level && character.level <= named.value.levels.max)
                .map(|named| named.value.profile.as_str());

            let base_profile = level_assignment.unwrap_or(default_profile);
            let assignment = self
                .definitions
                .monster_assignments
                .iter()
                .find(|named| named.value.monster == character.common.id);

            let (executed, executed_source) = match assignment {
                Some(assignment) if assignment.value.mode == AssignmentMode::Replace => (
                    vec![assignment.value.profile.as_str()],
                    profiles
                        .get(&assignment.value.profile)
                        .map(|entry| entry.source.clone()),
                ),
                Some(assignment) => (
                    vec![base_profile, assignment.value.profile.as_str()],
                    profiles.get(base_profile).map(|entry| entry.source.clone()),
                ),
                None => (
                    vec![base_profile],
                    profiles.get(base_profile).map(|entry| entry.source.clone()),
                ),
            };

            if executed.iter().any(|name| !profiles.contains_key(*name)) {
                // Already reported by earlier validations.
                continue;
            }

            let compiled_profiles: Vec<CompiledProfile> =
                executed.iter().map(|name| profiles[*name].profile.clone()).collect();

            let unique = unique_drops.as_ref().filter(|_| is_lootable_unique(character)).map(|drops| UniqueLoot {
                profiles: executed.iter().map(|name| self.without_replaced(name, &profiles[*name].profile)).collect(),
                drops: drops.clone(),
                bonuses: bonuses.clone(),
            });

            let uses_gold = compiled_profiles
                .iter()
                .chain(unique.iter().map(|unique| &*unique.drops))
                .chain(unique.iter().flat_map(|unique| unique.bonuses.iter().map(|(_, profile)| profile)))
                .flat_map(|profile| profile.rolls.iter())
                .any(|roll| {
                    roll.pool
                        .entries
                        .iter()
                        .any(|generator| matches!(generator, CompiledGenerator::Gold))
                });

            let gold_range = if uses_gold {
                match gold_range(self.gold, character.level, self.definitions.extend_gold_to_190) {
                    Some(range) if range.start() <= range.end() => Some((*range.start(), *range.end())),
                    Some(range) => {
                        issues.push(Self::issue_at(
                            source_or_config(self.directory, executed_source.as_ref()),
                            "generator",
                            Some(format!("gold for {}", character.common.id)),
                            format!(
                                "gold range for level {} is reversed ({}..={})",
                                character.level,
                                range.start(),
                                range.end()
                            ),
                        ));
                        None
                    },
                    // Some Media catalogues contain monsters above the levels
                    // covered by levelgold.txt. Gold is simply unavailable for
                    // those monsters; their other configured loot still applies.
                    None => None,
                }
            } else {
                None
            };

            self.validate_equipment_matches(character, &compiled_profiles, executed_source.as_ref(), issues);
            if let (Some(unique), Some(named)) = (&unique, &self.definitions.unique_loot) {
                for (_, profile) in unique.bonuses.iter() {
                    self.validate_equipment_matches(character, std::slice::from_ref(profile), Some(&named.source), issues);
                }
                self.validate_equipment_matches(
                    character,
                    std::slice::from_ref(&*unique.drops),
                    Some(&named.source),
                    issues,
                );
            }

            self.validate_output_limit(
                character,
                &compiled_profiles,
                executed_source.as_ref(),
                modifiers,
                issues,
            );

            plans.insert(
                character.common.ref_id,
                CompiledMonsterPlan {
                    monster_level: character.level,
                    rewards: Vec::new(),
                    gold_range,
                    profiles: compiled_profiles,
                    unique,
                },
            );
        }

        self.attach_rewards(&mut plans, profiles, issues);
        for (id, plan) in &plans {
            if plan.rewards.is_empty() {
                continue;
            }
            let extra: u64 = plan
                .rewards
                .iter()
                .map(|r| u64::from(r.max) * r.profile.rolls.len() as u64)
                .sum();
            let world = output_upper_bound(
                &plan.profiles,
                self.rate.min(1.0),
                WorstCaseFactors::from_modifiers(modifiers),
            );
            if world.saturating_add(extra) > MAX_DROPS_PER_DEATH as u64 {
                issues.push(self.issue(
                    "plan",
                    Some(id.to_string()),
                    format!("world and assigned rewards exceed {MAX_DROPS_PER_DEATH} drops"),
                ));
            }
        }
        // Named encounter groups use the generator's reserved space. Even a party
        // Unique with every optional reward must leave room for ordinary drops.
        self.attach_assigned_groups(&mut plans, issues);
        for (id, plan) in &plans {
            let bonus = plan.unique.iter().flat_map(|u| u.bonuses.iter())
                .map(|(_, p)| p.rolls.iter().fold(0usize, |n, r| n.saturating_add(r.attempts as usize)))
                .max().unwrap_or(0);
            if plan.reserved_drops().saturating_add(bonus) >= MAX_DROPS_PER_DEATH {
                issues.push(self.issue("plan", Some(id.to_string()), "assigned rewards leave no room for world drops".into()));
            }
        }
        plans
    }

    /// Validates that every equipment generator in an executed profile can
    /// produce output for this specific monster. Gold ranges are validated
    /// while resolving the plan's gold range.
    fn validate_equipment_matches(
        &self,
        character: &RefCharacterData,
        profiles: &[CompiledProfile],
        source: Option<&DefinitionSource>,
        issues: &mut Vec<LootValidationIssue>,
    ) {
        for profile in profiles {
            for roll in &profile.rolls {
                for generator in &roll.pool.entries {
                    if let CompiledGenerator::Equipment(candidates) = generator {
                        if !candidates.has_match(character.level) {
                            issues.push(Self::issue_at(
                                source_or_config(self.directory, source),
                                "generator",
                                Some(format!("equipment for {}", character.common.id)),
                                format!("equipment selector has no match for monster level {}", character.level),
                            ));
                        }
                    }
                }
            }
        }
    }

    /// Rejects definitions whose worst-case output for a single death exceeds
    /// the safety limit. The server's rate does not count here: a high rate
    /// must not stop the start, and a death never drops more than the limit.
    fn validate_output_limit(
        &self,
        character: &RefCharacterData,
        profiles: &[CompiledProfile],
        source: Option<&DefinitionSource>,
        modifiers: &CompiledModifiers,
        issues: &mut Vec<LootValidationIssue>,
    ) {
        let factors = WorstCaseFactors::from_modifiers(modifiers);
        let bound = output_upper_bound(profiles, self.rate.min(1.0), factors);
        if bound > MAX_DROPS_PER_DEATH as u64 {
            issues.push(Self::issue_at(
                source_or_config(self.directory, source),
                "plan",
                Some(character.common.id.clone()),
                format!(
                    "worst-case output of {} drops exceeds the safety limit of {}",
                    bound, MAX_DROPS_PER_DEATH
                ),
            ));
        }
    }
}

fn source_or_config(directory: &Path, source: Option<&DefinitionSource>) -> DefinitionSource {
    source.cloned().unwrap_or_else(|| DefinitionSource {
        path: directory.to_path_buf(),
        index: 0,
    })
}

/// Upper bound of generated drops for one death across the given profiles.
fn output_upper_bound(profiles: &[CompiledProfile], rate: f64, factors: WorstCaseFactors) -> u64 {
    let mut total = 0u64;
    for profile in profiles {
        for roll in &profile.rolls {
            let expected = (roll.chance * rate * factors.chance_multiplier).clamp(0.0, f64::from(u32::MAX));
            let successes_per_attempt = expected.ceil() as u64;
            total = total.saturating_add(
                (u64::from(roll.attempts))
                    .saturating_mul(factors.attempts_multiplier)
                    .saturating_mul(successes_per_attempt),
            );
        }
    }
    total
}

/// Reward chests and drop proxies carry a Unique rarity without being one.
fn is_lootable_unique(character: &RefCharacterData) -> bool {
    use silkroad_definitions::rarity::EntityRarityType;
    matches!(character.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
        && !character.common.id.contains("TREASUREBOX")
        && !character.common.id.ends_with("_DROP")
}

fn is_monster(character: &RefCharacterData) -> bool {
    use silkroad_definitions::type_id::{ObjectEntity, ObjectNonPlayer};
    matches!(
        ObjectType::from_type_id(&character.common.type_id),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(
            ObjectMonster::General
        ))))
    )
}

#[test]
fn gold_extension_only_fills_missing_levels_from_141_through_190() {
    use silkroad_data::gold::RefGold;
    let gold = GoldMap::new(HashMap::from([
        (121, RefGold { level: 121, min: 448, max: 941 }),
        (130, RefGold { level: 130, min: 480, max: 1007 }),
        (131, RefGold { level: 131, min: 483, max: 1014 }),
        (140, RefGold { level: 140, min: 515, max: 1080 }),
        (145, RefGold { level: 145, min: 500, max: 900 }),
    ]));
    assert_eq!(gold_range(&gold, 139, true), None);
    assert_eq!(gold_range(&gold, 140, true), Some(515..=1080));
    assert_eq!(gold_range(&gold, 141, false), None);
    assert_eq!(gold_range(&gold, 141, true), Some(518..=1088));
    assert_eq!(gold_range(&gold, 142, true), None); // No level 122 in this catalogue.
    assert_eq!(gold_range(&gold, 145, true), Some(500..=900));
    assert_eq!(gold_range(&gold, 160, true), Some(585..=1227));
    assert_eq!(gold_range(&gold, 161, true), Some(588..=1235));
    assert_eq!(gold_range(&gold, 180, true), Some(655..=1374));
    assert_eq!(gold_range(&gold, 181, true), Some(658..=1382));
    assert_eq!(gold_range(&gold, 190, true), Some(690..=1448));
    assert_eq!(gold_range(&gold, 191, true), None);
}
