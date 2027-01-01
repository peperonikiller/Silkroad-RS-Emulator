mod distributions;
mod generators;
mod modifiers;
mod plans;
mod profiles;

use crate::definition::{load_definitions, DefinitionSource, LootStartupError, LootValidationIssue, MergedDefinitions, OriginDef};
use crate::runtime::{AreaEquipment, CompiledProfile, GoldItemReferences, LootTables};
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::common::RefOrigin;
use silkroad_data::datamap::DataMap;
use silkroad_data::gold::GoldMap;
use silkroad_data::itemdata::RefItemData;
use std::collections::HashMap;
use std::path::Path;

impl LootTables {
    /// Loads every loot definition below the configured directory, validates
    /// them against the Media catalogue, and compiles them into immutable
    /// runtime tables. Any invalid definition aborts startup.
    pub fn load_and_compile(
        directory: &Path,
        rate: f64,
        items: &'static DataMap<RefItemData>,
        monsters: &'static DataMap<RefCharacterData>,
        gold: &'static GoldMap,
    ) -> Result<Self, LootStartupError> {
        let rows = crate::managed::read_drops(directory)?;
        Self::compile_preview(directory, rate, items, monsters, gold, &rows)
    }

    /// Validate the exact candidate against all other pools without changing disk or live state.
    pub fn compile_preview(
        directory: &Path,
        rate: f64,
        items: &'static DataMap<RefItemData>,
        monsters: &'static DataMap<RefCharacterData>,
        gold: &'static GoldMap,
        rows: &[crate::managed::ManagedDrop],
    ) -> Result<Self, LootStartupError> {
        let mut definitions = load_definitions(directory)?;
        crate::managed::append(directory, &mut definitions, rows);
        LootCompiler::new(definitions, directory, rate, items, monsters, gold).compile()
    }
}

struct LootCompiler<'a> {
    definitions: MergedDefinitions,
    directory: &'a Path,
    rate: f64,
    items: &'static DataMap<RefItemData>,
    monsters: &'static DataMap<RefCharacterData>,
    gold: &'static GoldMap,
}

/// A compiled profile together with its originating definition, so later
/// stages can attribute diagnostics.
struct CompiledProfileEntry {
    profile: CompiledProfile,
    source: DefinitionSource,
}

impl<'a> LootCompiler<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        definitions: MergedDefinitions,
        directory: &'a Path,
        rate: f64,
        items: &'static DataMap<RefItemData>,
        monsters: &'static DataMap<RefCharacterData>,
        gold: &'static GoldMap,
    ) -> Self {
        Self {
            definitions,
            directory,
            rate,
            items,
            monsters,
            gold,
        }
    }

    fn compile(self) -> Result<LootTables, LootStartupError> {
        let mut issues = Vec::new();

        self.validate_rate(&mut issues);
        let gold_items = self.resolve_gold_items(&mut issues);
        let modifiers = self.compile_modifiers(&mut issues);
        let default_profile = self.require_default_profile(&mut issues);
        let profiles = self.compile_all_profiles(&mut issues);
        self.validate_level_assignments(&mut issues);
        self.validate_monster_assignments(&profiles, &mut issues);

        let areas = self.compile_areas(&mut issues);

        let plans = match (&default_profile, &gold_items) {
            (Some(default), Ok(_)) => self.build_plans(default, &profiles, &modifiers, &mut issues),
            _ => HashMap::new(),
        };

        if issues.is_empty() {
            let mut tables = LootTables::new(
                plans,
                gold_items.expect("checked above"),
                modifiers,
                self.rate,
                areas,
            );
            self.compile_character_rewards(&mut tables, &mut issues);
            if issues.is_empty() { Ok(tables) } else { Err(LootStartupError::Validation(issues)) }
        } else {
            Err(LootStartupError::Validation(issues))
        }
    }

    fn compile_areas(&self, issues: &mut Vec<LootValidationIssue>) -> AreaEquipment {
        let mut areas = AreaEquipment::default();
        for named in &self.definitions.area_equipment {
            let origin = match named.value.origin {
                OriginDef::Chinese => RefOrigin::Chinese,
                OriginDef::European => RefOrigin::European,
            };
            let mut twice = |place: String| {
                issues.push(Self::issue_at(named.source.clone(), "area equipment", Some(place), "listed twice".into()));
            };
            for area in &named.value.areas {
                if areas.names.insert(area.clone(), origin).is_some() {
                    twice(area.clone());
                }
            }
            for &region in &named.value.regions {
                if areas.regions.insert(region, origin).is_some() {
                    twice(region.to_string());
                }
            }
        }
        areas
    }

    fn source_path(&self) -> std::path::PathBuf {
        self.directory.to_path_buf()
    }

    fn compile_character_rewards(&self, tables: &mut LootTables, issues: &mut Vec<LootValidationIssue>) {
        use std::collections::HashSet;
        let mut groups = HashSet::new();
        for group in &self.definitions.character_rewards {
            let problem = |reason| self.issue("character reward", Some(group.name.clone()), reason);
            if group.name.is_empty() || !groups.insert(&group.name) || group.items.is_empty() || group.targets.is_empty() {
                issues.push(problem("empty or duplicate group".into()));
                continue;
            }
            let mut entries = Vec::new();
            let mut total = 0;
            for (code, weight) in &group.items {
                let allowed = crate::CHARACTER_ITEMS.iter().copied().find(|name| *name == code);
                let Some(name) = allowed.filter(|_| self.items.find_code(code).is_some_and(|item| {
                    item.common.service && !item.can_trade && !item.public_drop && item.max_stack_size > 0
                        && matches!(item.common.type_id, silkroad_definitions::TypeId(3, 3, ..))
                })) else {
                    issues.push(problem(format!("unsupported character item {code}")));
                    continue;
                };
                if *weight == 0 || *weight > 10_000 - total || entries.iter().any(|&(old, _)| old == name) {
                    issues.push(problem(format!("invalid share or duplicate item {code}")));
                    continue;
                }
                total += *weight;
                entries.push((name, total));
            }
            let mut seen = HashSet::new();
            for (code, min, max) in &group.targets {
                let Some(id) = self.monsters.find_code(code).map(|m| m.common.ref_id).filter(|id| tables.has_plan(*id)) else {
                    issues.push(problem(format!("unknown target {code}")));
                    continue;
                };
                let draws = tables.character.entry(id).or_default();
                if !seen.insert(id) || min > max || *max == 0
                    || draws.iter().map(|d| usize::from(d.max)).sum::<usize>() + usize::from(*max) > 8 {
                    issues.push(problem(format!("invalid or duplicate target {code}")));
                    continue;
                }
                draws.push(crate::character::Draw { items: entries.clone(), min: *min, max: *max });
            }
        }
    }

    fn issue(&self, kind: &'static str, name: Option<String>, reason: String) -> LootValidationIssue {
        LootValidationIssue {
            source: self.source_path(),
            kind,
            name,
            reason,
            original_source: None,
        }
    }

    fn issue_at(
        source: DefinitionSource,
        kind: &'static str,
        name: Option<String>,
        reason: String,
    ) -> LootValidationIssue {
        LootValidationIssue {
            source: source.path.clone(),
            kind,
            name,
            reason,
            original_source: None,
        }
    }

    fn validate_rate(&self, issues: &mut Vec<LootValidationIssue>) {
        if !self.rate.is_finite() || self.rate < 0.0 {
            issues.push(self.issue(
                "configuration",
                Some(String::from("rate")),
                format!("global loot rate must be finite and non-negative, was {}", self.rate),
            ));
        }
    }

    fn resolve_gold_items(&self, issues: &mut Vec<LootValidationIssue>) -> Result<GoldItemReferences, ()> {
        GoldItemReferences::resolve(self.items).map_err(|missing| {
            issues.push(self.issue(
                "catalogue",
                Some(String::from("gold items")),
                format!(
                    "gold item references are missing from the media catalogue: {:?}",
                    missing
                ),
            ));
        })
    }

    fn require_default_profile(&self, issues: &mut Vec<LootValidationIssue>) -> Option<String> {
        match &self.definitions.default_profile {
            Some(default) => Some(default.value.clone()),
            None => {
                issues.push(self.issue(
                    "default profile",
                    None,
                    String::from("exactly one default profile must be declared"),
                ));
                None
            },
        }
    }
}

#[cfg(test)]
mod tests;
