use super::{
    AreaEquipment,    CompiledGenerator, CompiledModifier, CompiledModifiers, CompiledMonsterPlan, CompiledPool, GoldItemReferences,
    LootRandom,
};
use silkroad_data::common::RefOrigin;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::Region;
use silkroad_game_base::{Item, ItemTypeData};
use std::collections::HashMap;

/// Defensive upper bound of generated drops per monster death. Configurations
/// able to exceed this limit are rejected during startup compilation.
pub(crate) const MAX_DROPS_PER_DEATH: usize = 128;

/// Immutable, precompiled runtime representation of all loot definitions.
pub struct LootTables {
    pub(crate) character: HashMap<u32, Vec<crate::character::Draw>>,
    plans: HashMap<u32, CompiledMonsterPlan>,
    gold_items: GoldItemReferences,
    modifiers: CompiledModifiers,
    rate: f64,
    areas: AreaEquipment,
}

/// How and where a monster died, as far as its loot depends on it.
#[derive(Clone, Copy, Default)]
pub struct Kill {
    /// Another monster summoned it. It never gets the special loot of a Unique.
    pub summoned: bool,
    pub region: Option<u16>,
}

impl std::fmt::Debug for LootTables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LootTables")
            .field("plan_count", &self.plans.len())
            .field("rate", &self.rate)
            .finish()
    }
}

impl LootTables {
    pub(crate) fn new(
        plans: HashMap<u32, CompiledMonsterPlan>,
        gold_items: GoldItemReferences,
        modifiers: CompiledModifiers,
        rate: f64,
        areas: AreaEquipment,
    ) -> Self {
        Self {
            character: HashMap::new(),
            plans,
            gold_items,
            modifiers,
            rate,
            areas,
        }
    }

    /// Resolves the configured area names with the rows of `refregion.txt`. Returns the names
    /// without a region, which are most likely misspelt.
    pub fn bind_areas<'a>(&mut self, rows: impl IntoIterator<Item = (u16, &'a str)>) -> Vec<String> {
        let AreaEquipment { names, regions } = &mut self.areas;
        let mut unknown: std::collections::BTreeSet<&str> = names.keys().map(String::as_str).collect();
        for (region, area) in rows {
            if let Some(&origin) = names.get(area) {
                unknown.remove(area);
                regions.entry(region).or_insert(origin);
            }
        }
        unknown.into_iter().map(String::from).collect()
    }

    /// The only people whose equipment drops here. Caves and dungeons drop both.
    fn people(&self, region: u16) -> Option<RefOrigin> {
        self.areas.regions.get(&region).copied().filter(|_| !Region::new(region).is_dungeon())
    }

    /// Level used to compile the loot plan for this monster.
    pub fn monster_level(&self, monster_ref_id: u32) -> Option<u8> {
        self.plans.get(&monster_ref_id).map(|plan| plan.monster_level)
    }

    pub fn has_plan(&self, monster_ref_id: u32) -> bool {
        self.plans.contains_key(&monster_ref_id)
    }

    #[cfg(test)]
    pub(crate) fn plans(&self) -> &HashMap<u32, CompiledMonsterPlan> {
        &self.plans
    }

    /// Constructs a gold drop item with the appropriate visual tier.
    pub fn gold_item(&self, amount: u32) -> Item {
        self.gold_items.construct_item(amount)
    }

    /// Generates the drops for a dead monster. Unknown monster reference ids
    /// yield no loot; callers are expected to warn about them.
    pub fn generate(&self, monster_ref_id: u32, rarity: EntityRarity, rng: &mut impl LootRandom) -> Vec<Item> {
        self.generate_for(monster_ref_id, rarity, Kill::default(), rng)
    }

    pub fn generate_for(
        &self,
        monster_ref_id: u32,
        rarity: EntityRarity,
        kill: Kill,
        rng: &mut impl LootRandom,
    ) -> Vec<Item> {
        self.generate_with_respawn(monster_ref_id, rarity, kill, 0, rng)
    }

    /// Pass zero for unscheduled kills. The mean comes from the server's
    /// configured interval, never the timer remaining at the moment of death.
    pub fn generate_with_respawn(
        &self,
        monster_ref_id: u32,
        rarity: EntityRarity,
        kill: Kill,
        mean_seconds: u64,
        rng: &mut impl LootRandom,
    ) -> Vec<Item> {
        let Some(plan) = self.plans.get(&monster_ref_id) else {
            return Vec::new();
        };

        let kind_modifier = self.modifiers.for_kind(rarity.kind());
        let party_modifier = rarity.is_party().then(|| self.modifiers.party()).flatten();

        let attempts_multiplier =
            kind_modifier.map_or(1, |m| m.attempts_multiplier) * party_modifier.map_or(1, |m| m.attempts_multiplier);
        let chance_multiplier =
            kind_modifier.map_or(1.0, |m| m.chance_multiplier) * party_modifier.map_or(1.0, |m| m.chance_multiplier);
        let gold_multiplier = kind_modifier.map_or(1.0, |m| m.gold_amount_multiplier)
            * party_modifier.map_or(1.0, |m| m.gold_amount_multiplier);
        let stack_multiplier = kind_modifier.map_or(1.0, |m| m.stack_amount_multiplier)
            * party_modifier.map_or(1.0, |m| m.stack_amount_multiplier);

        // Reserve space even when a high global world rate saturates the cap.
        let mut items = Vec::new();
        let is_unique = matches!(rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2);
        let unique = plan.unique.as_ref().filter(|_| is_unique && !kill.summoned);
        let bonus = unique.and_then(|u| u.bonuses.iter().rev().find(|(seconds, _)| *seconds <= mean_seconds))
            .map(|(_, profile)| profile);
        let extra = bonus.into_iter().flat_map(|p| &p.rolls).map(|r| r.attempts as usize).sum::<usize>();
        let world_limit = MAX_DROPS_PER_DEATH.saturating_sub(plan.reserved_drops() + extra);
        let people = kill.region.and_then(|region| self.people(region));
        'outer: for profile in unique.map_or(&plan.profiles, |unique| &unique.profiles) {
            for roll in &profile.rolls {
                // Per attempt: expected selections scaled by global rate and
                // chance modifiers, split into guaranteed selections plus one
                // probabilistic selection for the fractional remainder.
                let expected = roll.chance * self.rate * chance_multiplier;
                let guaranteed = expected.floor();
                let remainder = expected - guaranteed;
                for _ in 0..roll.attempts.saturating_mul(attempts_multiplier) {
                    for _ in 0..(guaranteed as usize) {
                        if items.len() >= world_limit {
                            break 'outer;
                        }
                        self.execute(
                            plan,
                            &roll.pool,
                            kind_modifier,
                            party_modifier,
                            gold_multiplier,
                            stack_multiplier,
                            people,
                            rng,
                            &mut items,
                        );
                    }
                    if remainder > 0.0 && rng.probability(remainder) {
                        if items.len() >= world_limit {
                            break 'outer;
                        }
                        self.execute(
                            plan,
                            &roll.pool,
                            kind_modifier,
                            party_modifier,
                            gold_multiplier,
                            stack_multiplier,
                            people,
                            rng,
                            &mut items,
                        );
                    }
                }
            }
        }
        // Fixed counts. Only the gold amount and the plus level keep the Unique bonus.
        for roll in unique.iter().flat_map(|unique| &unique.drops.rolls).chain(bonus.into_iter().flat_map(|p| &p.rolls)) {
            for _ in 0..roll.attempts {
                if roll.chance >= 1.0 || (roll.chance > 0.0 && rng.probability(roll.chance)) {
                    let gold = kind_modifier.map_or(1.0, |m| m.gold_amount_multiplier);
                    self.execute(plan, &roll.pool, kind_modifier, None, gold, 1.0, people, rng, &mut items);
                }
            }
        }
        // Per-kill odds, independent of world rate, party and Unique multipliers.
        for reward in &plan.rewards {
            for roll in &reward.profile.rolls {
                if roll.chance == 0.0 || (roll.chance < 1.0 && !rng.probability(roll.chance)) {
                    continue;
                }
                let copies = if reward.min == reward.max {
                    u32::from(reward.min)
                } else {
                    rng.range(reward.min.into(), reward.max.into())
                };
                for _ in 0..copies {
                    self.execute(plan, &roll.pool, None, None, 1.0, 1.0, people, rng, &mut items);
                }
            }
        }
        items
    }

    #[allow(clippy::too_many_arguments)]
    fn execute(
        &self,
        plan: &CompiledMonsterPlan,
        pool: &CompiledPool,
        kind_modifier: Option<&CompiledModifier>,
        party_modifier: Option<&CompiledModifier>,
        gold_multiplier: f64,
        stack_multiplier: f64,
        people: Option<RefOrigin>,
        rng: &mut impl LootRandom,
        items: &mut Vec<Item>,
    ) {
        let index = if pool.entries.len() > 1 {
            let drawn = rng.below(pool.total_weight);
            pool.cumulative_weights.partition_point(|threshold| *threshold <= drawn)
        } else {
            0
        };
        match &pool.entries[index] {
            CompiledGenerator::Gold => {
                let Some((min_amount, max_amount)) = plan.gold_range else {
                    return;
                };
                let amount = if min_amount == max_amount {
                    min_amount
                } else {
                    rng.range(min_amount, max_amount)
                };
                let amount = scale_amount(amount, gold_multiplier);
                items.push(self.gold_items.construct_item(amount));
            },
            CompiledGenerator::Item { reference, amount } => {
                let amount = scale_amount(u32::from(amount.sample(rng)), stack_multiplier)
                    .min(u32::from(reference.max_stack_size)) as u16;
                items.push(Item {
                    reference,
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    variance: None,
                    type_data: ItemTypeData::Consumable { amount },
                });
            },
            CompiledGenerator::AssignedEquipment(reference) => {
                items.push(Item {
                    reference,
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    variance: None,
                    type_data: ItemTypeData::Equipment {
                        upgrade_level: 0,
                        durability: None,
                    },
                });
            },
            CompiledGenerator::Equipment(candidates) => {
                let Some(reference) = candidates.select(plan.monster_level, people, rng) else {
                    return;
                };
                let mut upgrade = candidates.sample_upgrade(rng);
                for modifier in [kind_modifier, party_modifier].into_iter().flatten() {
                    upgrade = upgrade.saturating_add(modifier.equipment_upgrade_bonus.sample(rng));
                }
                items.push(Item {
                    reference,
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    variance: None,
                    type_data: ItemTypeData::Equipment {
                        upgrade_level: upgrade,
                        durability: None,
                    },
                });
            },
        }
    }
}

fn scale_amount(amount: u32, multiplier: f64) -> u32 {
    let scaled = (f64::from(amount) * multiplier).floor();
    scaled.clamp(0.0, f64::from(u32::MAX)) as u32
}
