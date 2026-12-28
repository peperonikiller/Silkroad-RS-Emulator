//! Joymax-faithful `_RefRegionBindAssocServer` architecture:
//! - Every named world area (`CHINA`, `West_China`, `Oasis_Kingdom`, `Eu`, `ARABIA_TOWN`, ...)
//!   maps to a numeric `assoc_server: u16`:
//!     * `0` => DISABLED / UNLOADED completely (zero NavMesh RAM, zero mob spawns, zero CPU ticks!)
//!     * `1` => Owned and simulated by GameServer ID 1
//!     * `2` => Owned and simulated by GameServer ID 2
//!     * `N` => Owned and simulated by GameServer ID N

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaBindingStatus {
    pub area_name: String,
    /// `0` = Disabled/Unloaded, `1..=N` = Numeric GameServer ID.
    pub assoc_server: u16,
    pub region_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegionBindConfigFile {
    /// Map of Joymax AreaName -> AssocServer (`0` = disabled, `1..=N` = GameServer ID).
    pub areas: BTreeMap<String, u16>,
    /// Optional explicit RegionID -> AreaName overrides (supplements `refregion.txt`).
    #[serde(default)]
    pub region_areas: BTreeMap<u16, String>,
}

#[derive(Debug, Clone, Default)]
pub struct RegionBindAssocTable {
    /// AreaName (canonical) -> AssocServer (`0` = disabled, `>= 1` = GS ID).
    area_to_gs: BTreeMap<String, u16>,
    /// Lowercased AreaName -> canonical AreaName (case-insensitive lookup matching SQL Server).
    area_ci: HashMap<String, String>,
    /// RegionID (`u16`, dungeon IDs stored as unsigned bits e.g. `-32767i16 as u16 = 0x8001`) -> AreaName.
    region_to_area: HashMap<u16, String>,
}

impl RegionBindAssocTable {
    pub fn from_config(cfg: &RegionBindConfigFile) -> Self {
        let mut table = Self::default();
        for (area, &gs_id) in &cfg.areas {
            table.set_area_binding(area.clone(), gs_id);
        }
        for (&region_id, area) in &cfg.region_areas {
            table.bind_region_to_area(region_id, area);
        }
        table
    }

    pub fn set_area_binding(&mut self, area_name: String, assoc_server: u16) {
        let key_ci = area_name.to_ascii_lowercase();
        let canonical = self
            .area_ci
            .entry(key_ci)
            .or_insert_with(|| area_name.clone())
            .clone();
        self.area_to_gs.insert(canonical, assoc_server);
    }

    pub fn bind_region_to_area(&mut self, region_id: u16, area_name: &str) {
        let key_ci = area_name.to_ascii_lowercase();
        let canonical = self
            .area_ci
            .entry(key_ci)
            .or_insert_with(|| area_name.to_string())
            .clone();
        self.area_to_gs.entry(canonical.clone()).or_insert(0);
        self.region_to_area.insert(region_id, canonical);
    }

    /// Parse Joymax `refregion.txt` (tab-separated: col 0 = signed RegionID, col 3 = AreaName)
    /// and link every RegionID to its AreaName without overriding existing `assoc_server` numbers.
    pub fn load_refregion_tsv(&mut self, tsv: &str) -> usize {
        let mut loaded = 0usize;
        for line in tsv.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            let parts: Vec<&str> = trimmed.split('\t').collect();
            if parts.len() < 4 {
                continue;
            }
            let raw_id = parts[0].trim();
            let area = parts[3].trim();
            if area.is_empty() {
                continue;
            }
            let region_u16 = if let Ok(signed) = raw_id.parse::<i16>() {
                signed as u16
            } else if let Ok(unsigned) = raw_id.parse::<u16>() {
                unsigned
            } else {
                continue;
            };
            self.bind_region_to_area(region_u16, area);
            loaded += 1;
        }
        loaded
    }

    /// Returns `Some(gs_id)` if the region's area has `assoc_server >= 1`, or `None` if `0` (disabled) / unknown.
    pub fn owner_gs_id(&self, region_id: u16) -> Option<u16> {
        let area = self.region_to_area.get(&region_id)?;
        let &gs_id = self.area_to_gs.get(area)?;
        if gs_id == 0 {
            None
        } else {
            Some(gs_id)
        }
    }

    pub fn is_region_enabled(&self, region_id: u16) -> bool {
        self.owner_gs_id(region_id).is_some()
    }

    /// Areas of the configuration without a region in the client's data. Most likely a wrong name,
    /// and the area that was meant stays off.
    pub fn unknown_areas(&self) -> impl Iterator<Item = &str> {
        let known: HashSet<&String> = self.region_to_area.values().collect();
        self.area_to_gs.keys().filter(move |area| !known.contains(area)).map(String::as_str)
    }

    /// Exact set of RegionIDs that `GameServer #gs_id` MUST load (NavMesh + Spawners).
    /// All areas with `assoc_server == 0` are excluded completely to save RAM & CPU!
    pub fn regions_for_gs(&self, gs_id: u16) -> HashSet<u16> {
        if gs_id == 0 {
            return HashSet::new();
        }
        self.region_to_area
            .iter()
            .filter_map(|(&rid, area)| {
                let owner = self.area_to_gs.get(area).copied().unwrap_or(0);
                (owner == gs_id).then_some(rid)
            })
            .collect()
    }

    /// Exact list of enabled AreaNames assigned to `GameServer #gs_id`.
    pub fn areas_for_gs(&self, gs_id: u16) -> Vec<String> {
        if gs_id == 0 {
            return Vec::new();
        }
        self.area_to_gs
            .iter()
            .filter_map(|(area, &owner)| (owner == gs_id).then_some(area.clone()))
            .collect()
    }

    /// Summary of all areas for Windows SMC & Admin API (`0 = DISABLED`, `1..N = GS #N`).
    pub fn area_summary(&self) -> Vec<AreaBindingStatus> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for area in self.region_to_area.values() {
            *counts.entry(area.as_str()).or_insert(0) += 1;
        }
        self.area_to_gs
            .iter()
            .map(|(area, &assoc_server)| AreaBindingStatus {
                area_name: area.clone(),
                assoc_server,
                region_count: counts.get(area.as_str()).copied().unwrap_or(0),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assoc_server_zero_disables_area_and_nonzero_assigns_numeric_gs_id() {
        let mut tbl = RegionBindAssocTable::default();
        tbl.set_area_binding("CHINA".into(), 1);
        tbl.set_area_binding("Oasis_Kingdom".into(), 2);
        tbl.set_area_binding("ARABIA_TOWN".into(), 0); // Disabled!

        let sample_tsv = "\
25000\t168\t97\tCHINA
25001\t169\t97\tCHINA
23687\t135\t92\tOasis_Kingdom
21850\t90\t85\tARABIA_TOWN
-32767\t1\t128\tCHINA
";
        assert_eq!(tbl.load_refregion_tsv(sample_tsv), 5);

        // GS #1 gets CHINA (including dungeon 0x8001)
        assert_eq!(tbl.owner_gs_id(25000), Some(1));
        assert_eq!(tbl.owner_gs_id(0x8001), Some(1));
        assert_eq!(tbl.regions_for_gs(1).len(), 3);

        // GS #2 gets Oasis_Kingdom
        assert_eq!(tbl.owner_gs_id(23687), Some(2));
        assert_eq!(tbl.regions_for_gs(2).len(), 1);

        // ARABIA_TOWN has assoc_server == 0 -> DISABLED (unloaded everywhere!)
        assert_eq!(tbl.owner_gs_id(21850), None);
        assert!(!tbl.is_region_enabled(21850));
        assert!(tbl.regions_for_gs(0).is_empty());

        assert_eq!(tbl.unknown_areas().count(), 0);
        tbl.set_area_binding("china_town".into(), 1);
        assert_eq!(tbl.unknown_areas().collect::<Vec<_>>(), ["china_town"]);
    }
}
