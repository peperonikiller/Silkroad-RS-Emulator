//! Set effects of iSRO 1.696. The client counts the worn pieces and shows the
//! effect by itself, so no packet exists. The server only has to apply it.
use super::alchemy::stones::catalog::table;
use pk2_sync::sync::Pk2;
use silkroad_data::FileError;
use silkroad_game_base::{Inventory, Item};
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::OnceLock;

/// MATTR_REINFORCE_ITEM_SET and MATTR_RESIST_ALL_SET.
const REINFORCE: u32 = 389;
const RESIST_ALL: u32 = 390;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Effect {
    /// Extra enhancement levels of every worn piece of the set (01060C00).
    reinforce: u8,
    /// Percent, for all resistances (00F69B6F).
    resist: u16,
}

#[derive(Default)]
struct Catalog {
    /// (pieces, effect) per set, ascending.
    sets: HashMap<u8, Vec<(usize, Effect)>>,
}
static CATALOG: OnceLock<Catalog> = OnceLock::new();

impl Catalog {
    fn parse(sets: &str, options: &str) -> Self {
        let mut groups: HashMap<u32, Effect> = HashMap::new();
        for line in options.lines() {
            // service, group, kind, code, option, degree, value
            let f: Vec<_> = line.split('\t').map(str::trim).collect();
            if f.len() < 7 || f[0] != "1" {
                continue;
            }
            let (Ok(group), Ok(option), Ok(value)) = (f[1].parse(), f[4].parse(), f[6].parse::<u16>()) else {
                continue;
            };
            match option {
                REINFORCE => groups.entry(group).or_default().reinforce = value.min(255) as u8,
                RESIST_ALL => groups.entry(group).or_default().resist = value,
                _ => {},
            }
        }
        let mut catalog = Self::default();
        for line in sets.lines() {
            let f: Vec<_> = line.split('\t').map(str::trim).collect();
            let (Some(&"1"), Some(Ok(id))) = (f.first(), f.get(1).map(|v| v.parse())) else {
                continue;
            };
            // Column 7 is a mask for the length of the list, column 8 starts
            // with the option group for two pieces.
            let tiers: Vec<_> = f
                .iter()
                .skip(8)
                .enumerate()
                .filter_map(|(i, group)| Some((i + 2, *groups.get(&group.parse().ok()?)?)))
                .collect();
            if !tiers.is_empty() {
                catalog.sets.insert(id, tiers);
            }
        }
        catalog
    }
}

pub(crate) fn load(media: &Pk2<impl Read + Seek>) -> Result<(), FileError> {
    let _ = CATALOG.set(Catalog::parse(
        &table(media, "refsetitemgroup.txt")?,
        &table(media, "refmagicoptgroup.txt")?,
    ));
    Ok(())
}

/// The active effects of the worn sets.
#[derive(Default)]
pub(crate) struct Worn(HashMap<u8, Effect>);

impl Worn {
    pub(crate) fn of(inventory: &Inventory) -> Self {
        CATALOG
            .get()
            .map_or_else(Self::default, |catalog| Self::with(catalog, inventory))
    }

    fn with(catalog: &Catalog, inventory: &Inventory) -> Self {
        let mut pieces: HashMap<u8, usize> = HashMap::new();
        for (_, item) in inventory.equipment_items() {
            // Like all other bonuses, a broken piece gives nothing.
            if item.reference.combat.set_id != 0 && !item.broken() {
                *pieces.entry(item.reference.combat.set_id).or_default() += 1;
            }
        }
        Self(
            pieces
                .into_iter()
                .filter_map(|(set, count)| {
                    // The client looks down from the count and stops at the
                    // first step (010654A6), so the steps do not add up.
                    let steps = catalog.sets.get(&set)?;
                    let (_, effect) = steps.iter().rev().find(|(needed, _)| *needed <= count)?;
                    Some((set, *effect))
                })
                .collect(),
        )
    }

    pub(crate) fn reinforce(&self, item: &Item) -> u8 {
        self.0.get(&item.reference.combat.set_id).map_or(0, |e| e.reinforce)
    }

    pub(crate) fn resist(&self) -> u16 {
        self.0.values().map(|e| e.resist).sum()
    }
}

#[cfg(test)]
#[path = "sets_tests.rs"]
mod tests;
