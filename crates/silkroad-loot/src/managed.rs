//! Operator additions are deliberately separate from versioned reference pools.
use crate::definition::{AssignedGroup, MergedDefinitions, NamedDefinition};
use crate::LootStartupError;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ManagedDrop {
    pub monster: String,
    pub item: String,
    /// Millionths of one independent roll per eligible death.
    pub ppm: u32,
}

pub const MANAGED_FILE: &str = "operator.drops";

pub fn read_drops(dir: &Path) -> Result<Vec<ManagedDrop>, LootStartupError> {
    let path = dir.join(MANAGED_FILE);
    match fs::read_to_string(&path) {
        Ok(s) => ron::from_str(&s).map_err(|source| LootStartupError::FileParse { path, source }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(source) => Err(LootStartupError::DirectoryIo { path, source }),
    }
}

pub fn encode_drops(rows: &[ManagedDrop]) -> Result<String, ron::Error> {
    ron::ser::to_string_pretty(rows, ron::ser::PrettyConfig::default())
}

pub(crate) fn append(dir: &Path, defs: &mut MergedDefinitions, rows: &[ManagedDrop]) {
    let path = dir.join(MANAGED_FILE);
    for (index, row) in rows.iter().enumerate() {
        // Use the normal assignment validator for IDs, payloads, duplicates,
        // chance and the death budget. Duplicate pairs have the same name.
        let group = AssignedGroup {
            name: format!("operator:{}:{}", row.monster, row.item),
            items: vec![(row.item.clone(), 1)],
            targets: vec![(row.monster.clone(), f64::from(row.ppm) / 1_000_000.0, 1, 1)],
        };
        defs.assigned_groups.push(NamedDefinition::new(&path, index, group));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_is_empty_but_corrupt_is_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANAGED_FILE);
        assert!(read_drops(dir.path()).unwrap().is_empty());
        let rows = vec![ManagedDrop {
            monster: "MOB_CH_TIGER".into(),
            item: "ITEM_X".into(),
            ppm: 5,
        }];
        fs::write(&path, encode_drops(&rows).unwrap()).unwrap();
        assert_eq!(read_drops(dir.path()).unwrap(), rows);
        fs::write(&path, "[").unwrap();
        assert!(read_drops(dir.path()).is_err());
    }
}
