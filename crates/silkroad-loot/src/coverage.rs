//! Structural coverage, including low-probability rolls missed by sampling.
use crate::runtime::{CompiledGenerator, LootTables};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Default, Serialize)]
pub struct Coverage {
    pub gold: Option<(u32, u32)>,
    pub equipment: bool,
    pub assigned_gear: BTreeSet<String>,
    pub consumables: BTreeSet<String>,
    pub personal: bool,
    pub extra_groups: usize,
    pub respawn_tiers: Vec<u64>,
}

impl LootTables {
    /// Installed generators for an unsummoned kill. Includes all conditional
    /// respawn tiers. Area, modifiers and eligibility still apply at runtime.
    pub fn coverage(&self, id: u32, unique: bool) -> Option<Coverage> {
        let p = self.plans().get(&id)?;
        let mut out = Coverage {
            personal: self.character.contains_key(&id),
            extra_groups: p.rewards.len(),
            ..Default::default()
        };
        let special = p.unique.as_ref().filter(|_| unique);
        if let Some(u) = special {
            out.respawn_tiers = u.bonuses.iter().map(|(s, _)| *s).collect();
        }
        let base = special.map_or(&p.profiles, |u| &u.profiles);
        let profiles = base
            .iter()
            .chain(special.map(|u| u.drops.as_ref()))
            .chain(special.into_iter().flat_map(|u| u.bonuses.iter().map(|(_, b)| b)))
            .chain(p.rewards.iter().filter(|r| r.max > 0).map(|r| r.profile.as_ref()));
        for roll in profiles
            .flat_map(|p| &p.rolls)
            .filter(|r| r.attempts > 0 && r.chance > 0.)
        {
            for entry in &roll.pool.entries {
                match entry {
                    CompiledGenerator::Gold => out.gold = p.gold_range,
                    CompiledGenerator::Equipment(_) => out.equipment = true,
                    CompiledGenerator::AssignedEquipment(i) => {
                        out.assigned_gear.insert(i.common.id.clone());
                    },
                    CompiledGenerator::Item { reference, .. } => {
                        out.consumables.insert(reference.common.id.clone());
                    },
                }
            }
        }
        Some(out)
    }
}
