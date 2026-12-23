//! MagicOption rows identify options by (code, equipment degree). The wire
//! uses the actual RefMagicOpt ID, which is not a contiguous range per code.
use super::*;
use pk2_sync::sync::Pk2;
use silkroad_data::FileError;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Seek};

#[derive(Default)]
pub(super) struct Catalog {
    pub(super) options: HashMap<u32, Definition>,
    index: HashMap<String, HashMap<u8, u32>>,
    assignments: HashMap<(u8, u8, u8), HashSet<String>>,
    pub(super) special: super::special::Special,
}

pub(super) struct Definition {
    pub(super) id: u32,
    pub(super) code: String,
    pub(super) values: Vec<u16>,
    targets: Vec<String>,
}

impl Definition {
    pub(super) fn accepts(&self, target: &RefItemData) -> bool {
        let TypeId(3, 1, class, part) = target.common.type_id else {
            return false;
        };
        self.targets.iter().any(|tag| match tag.as_str() {
            "weapon" => class == 6,
            "shield" => class == 4,
            "armor" => matches!(class, 1..=3 | 9..=11),
            "helm" => matches!(class, 1..=3 | 9..=11) && part == 1,
            "mail" => matches!(class, 1..=3 | 9..=11) && part == 3,
            "pants" => matches!(class, 1..=3 | 9..=11) && part == 4,
            "accessory" => matches!(class, 5 | 12),
            "earring" => matches!(class, 5 | 12) && part == 1,
            "necklace" => matches!(class, 5 | 12) && part == 2,
            "ring" => matches!(class, 5 | 12) && part == 3,
            "avatar_special_armlet" => class == 14 && part == 1,
            _ => false,
        })
    }

    pub(super) fn charge(&self) -> bool {
        matches!(
            self.code.as_str(),
            IMMORTAL | STEADY | LUCKY | ASTRAL | APE | "MATTR_REPAIR"
        )
    }

    pub(super) fn roll(&self, rng: &mut impl rand::Rng) -> u32 {
        // The client supplies discrete possible values, but no verified
        // server weights. Give each nonzero entry one ticket, including ties.
        u32::from(self.values[rng.random_range(0..self.values.len())])
    }
}

pub(in crate::game::alchemy) fn table(media: &Pk2<impl Read + Seek>, file: &str) -> Result<String, FileError> {
    let mut bytes = Vec::new();
    media
        .open_file(&format!("/server_dep/silkroad/textdata/{file}"))?
        .read_to_end(&mut bytes)?;
    Ok(if let Some(raw) = bytes.strip_prefix(&[255, 254]) {
        let units = raw
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        String::from_utf16_lossy(&units)
    } else {
        // Identifiers and numeric columns are ASCII in single-byte Media.
        String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .to_owned()
    })
}

impl Catalog {
    pub(super) fn load(media: &Pk2<impl Read + Seek>) -> Result<Self, FileError> {
        let mut catalog = Self::default();
        for name in table(media, "magicoption.txt")?
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            catalog.add_options(&table(media, name)?);
        }
        catalog.add_assignments(&table(media, "magicoptionassign.txt")?);
        catalog.special = super::special::Special::parse(
            &table(media, "magicoptionassignfortradeequip.txt")?,
            &table(media, "refrnd_magicopt.txt")?,
            &table(media, "refrnd_magicopt_numratio.txt")?,
        );
        if catalog.index.is_empty() || catalog.assignments.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Missing alchemy option definitions").into());
        }
        Ok(catalog)
    }

    pub(super) fn add_assignments(&mut self, data: &str) {
        for line in data.lines() {
            let mut row = line.split('\t');
            if row.next() != Some("1") {
                continue;
            }
            let mut next = || row.next().and_then(|v| v.parse::<u8>().ok());
            let (Some(origin), Some(class), Some(part)) = (next(), next(), next()) else {
                continue;
            };
            self.assignments
                .entry((origin, class, part))
                .or_default()
                .extend(row.filter(|s| s.starts_with("MATTR_")).map(str::to_owned));
        }
    }

    pub(super) fn add_options(&mut self, data: &str) {
        for line in data.lines() {
            let f = line.split('\t').collect::<Vec<_>>();
            if f.len() < 31 || f[0] != "1" || !f[2].starts_with("MATTR_") {
                continue;
            }
            let (Ok(id), Ok(degree)) = (f[1].parse::<u32>(), f[4].parse::<u8>()) else {
                continue;
            };
            // MagicOption columns 8..10 carry two values each, high word first.
            let values = f[8..=10]
                .iter()
                .filter_map(|s| s.parse::<u32>().ok())
                .flat_map(|v| [(v >> 16) as u16, v as u16])
                .filter(|v| *v != 0)
                .collect::<Vec<_>>();
            if id == 0 || values.is_empty() {
                continue;
            }
            let targets = f[29..]
                .chunks_exact(2)
                .filter(|pair| pair[1] == "1")
                .map(|pair| pair[0].to_owned())
                .collect();
            self.index.entry(f[2].to_owned()).or_default().insert(degree, id);
            self.options.insert(
                id,
                Definition {
                    id,
                    code: f[2].to_owned(),
                    values,
                    targets,
                },
            );
        }
    }

    pub(super) fn option(&self, code: &str, degree: u8) -> Option<&Definition> {
        self.options.get(self.index.get(code)?.get(&degree)?)
    }

    pub(super) fn allowed(&self, target: &RefItemData, definition: &Definition) -> bool {
        let TypeId(3, 1, class, part) = target.common.type_id else {
            return false;
        };
        let Some(allowed) = self.assignments.get(&(target.common.country as u8, class, part)) else {
            return false;
        };
        // Astral, APE and the special slot-specific magic stones are not
        // ordinary random drops in MagicOptionAssign. Their valid item kinds
        // are defined directly in the corresponding MagicOption row.
        let code = definition.code.as_str();
        definition.accepts(target)
            && (allowed.contains(code)
                || matches!(
                    code,
                    ASTRAL
                        | APE
                        | "MATTR_CRITICAL"
                        | "MATTR_BLOCKRATE"
                        | "MATTR_RESIST_STUN"
                        | "MATTR_REGENHPMP"
                        | "MATTR_RESIST_CSMP"
                        | "MATTR_RESIST_DISEASE"
                        | "MATTR_RESIST_SLEEP"
                        | "MATTR_RESIST_FEAR"
                ))
            && (code != "MATTR_REPAIR" || target.common.id.contains("_HONOR"))
    }

    pub(super) fn resolve(&self, entry: u64) -> Option<&Definition> {
        self.options.get(&(entry as u32))
    }

    pub(super) fn index_of(&self, magic: &[u64], code: &str) -> Option<usize> {
        magic
            .iter()
            .position(|&entry| self.resolve(entry).is_some_and(|d| d.code == code))
    }

    pub(super) fn value(&self, magic: &[u64], code: &str) -> u32 {
        self.index_of(magic, code).map_or(0, |i| (magic[i] >> 32) as u32)
    }

    pub(super) fn spend(&self, magic: &mut Vec<u64>, code: &str) {
        if let Some(i) = self.index_of(magic, code) {
            if magic[i] >> 32 > 1 {
                magic[i] -= 1u64 << 32;
            } else {
                magic.remove(i);
            }
        }
    }
}
