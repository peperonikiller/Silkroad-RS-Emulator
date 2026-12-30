use crate::common::RefCommon;
use crate::{parse_file, DataEntry, DataMap, FileError, ParseError};
use pk2_sync::sync::Pk2;
use silkroad_definitions::Region;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU16;
use std::str::FromStr;

pub fn load_teleport_map(
    pk2: &Pk2<impl std::io::Read + std::io::Seek>,
) -> Result<HashMap<u16, TeleportLocation>, FileError> {
    let mut file = pk2.open_file("/server_dep/silkroad/textdata/TeleportData.txt")?;
    let teleports: Vec<TeleportLocation> = parse_file(&mut file)?;
    let map: HashMap<_, _> = teleports.into_iter().map(|gold| (gold.ref_id, gold)).collect();
    Ok(map)
}

pub fn load_optional_teleport_map(
    pk2: &Pk2<impl std::io::Read + std::io::Seek>,
) -> Result<HashMap<u32, OptionalTeleportLocation>, FileError> {
    let mut file = pk2.open_file("/server_dep/silkroad/textdata/refoptionalteleport.txt")?;
    let teleports: Vec<OptionalTeleportLocation> = parse_file(&mut file)?;
    let map: HashMap<_, _> = teleports.into_iter().map(|tp| (tp.id, tp)).collect();
    Ok(map)
}

pub struct OptionalTeleportLocation {
    pub active: bool,
    pub id: u32,
    pub name_key: String,
    pub min_level: u16,
    pub max_level: u16,
    pub region: Region,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl OptionalTeleportLocation {
    pub fn available(&self, level: u8) -> bool {
        self.active && self.name_key != "xxx"
            && u16::from(level) >= self.min_level
            && (self.max_level == 0 || u16::from(level) <= self.max_level)
    }
}

impl FromStr for OptionalTeleportLocation {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let elements = s.split('\t').collect::<Vec<&str>>();
        let active: u8 = elements.first().ok_or(ParseError::MissingColumn(0))?.parse()?;
        let id: u32 = elements.get(1).ok_or(ParseError::MissingColumn(1))?.parse()?;
        let region: i16 = elements.get(4).ok_or(ParseError::MissingColumn(4))?.parse()?;
        let x: f32 = elements.get(5).ok_or(ParseError::MissingColumn(5))?.parse()?;
        let y: f32 = elements.get(6).ok_or(ParseError::MissingColumn(6))?.parse()?;
        let z: f32 = elements.get(7).ok_or(ParseError::MissingColumn(7))?.parse()?;
        Ok(Self {
            active: active == 1,
            id,
            name_key: elements[3].to_owned(),
            min_level: elements.get(11).ok_or(ParseError::MissingColumn(11))?.parse()?,
            max_level: elements.get(12).ok_or(ParseError::MissingColumn(12))?.parse()?,
            region: (region as u16).into(),
            x,
            y,
            z,
        })
    }
}

pub fn load_teleport_links(pk2: &Pk2<impl std::io::Read + std::io::Seek>) -> Result<Vec<TeleportLink>, FileError> {
    let mut file = pk2.open_file("/server_dep/silkroad/textdata/TeleportLink.txt")?;
    let teleports: Vec<TeleportLink> = parse_file(&mut file)?;
    Ok(teleports)
}

pub fn load_teleport_buildings(
    pk2: &Pk2<impl std::io::Read + std::io::Seek>,
) -> Result<DataMap<TeleportBuilding>, FileError> {
    let mut file = pk2.open_file("/server_dep/silkroad/textdata/TeleportBuilding.txt")?;
    let buildings: Vec<TeleportBuilding> = parse_file(&mut file)?;
    Ok(DataMap::new(buildings))
}

pub fn load_fortress_gates(
    pk2: &Pk2<impl std::io::Read + std::io::Seek>,
) -> Result<HashSet<String>, FileError> {
    struct FortressGate {
        active: bool,
        gate_code: String,
    }

    impl FromStr for FortressGate {
        type Err = ParseError;

        fn from_str(line: &str) -> Result<Self, Self::Err> {
            let columns: Vec<_> = line.split('\t').collect();
            Ok(Self {
                active: columns[0].parse::<u8>()? == 1,
                gate_code: columns.get(5).ok_or(ParseError::MissingColumn(5))?.to_string(),
            })
        }
    }

    let mut file = pk2.open_file("/server_dep/silkroad/textdata/SiegeFortress.txt")?;
    let fortresses: Vec<FortressGate> = parse_file(&mut file)?;
    Ok(fortresses.into_iter().filter(|row| row.active).map(|row| row.gate_code).collect())
}

pub struct TeleportLocation {
    pub active: bool,
    pub ref_id: u16,
    pub code: String,
    pub name_key: String,
    pub npc_id: Option<NonZeroU16>,
    pub spawn_region: Region,
    pub spawn_x: i16,
    pub spawn_y: i16,
    pub spawn_z: i16,
    pub respawn_point: bool,
}

impl TeleportLocation {
    /// These services use a normal character spawn and its NPC menu.
    pub fn travel_npc(&self) -> Option<u32> {
        // Hasim, who opens the way into the Dimensional Desert, has another code than the others.
        let by_npc = self.code.starts_with("GATE_NPC_") || self.code == "GATE_DIMENSIONAL_DESERT_TK"
            // The Ancient Prophets in Baghdad and Hotan.
            || self.code.starts_with("GATE_TO_LAST_FIELD_IN_");
        (self.active && by_npc && !self.spawn_region.is_dungeon())
            .then_some(u32::from(self.npc_id?.get()))
    }
}

impl FromStr for TeleportLocation {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let elements = s.split('\t').collect::<Vec<&str>>();

        let region: i16 = elements.get(5).ok_or(ParseError::MissingColumn(5))?.parse()?;
        let npc_id: u16 = elements.get(3).ok_or(ParseError::MissingColumn(3))?.parse()?;
        let active: u8 = elements.get(0).ok_or(ParseError::MissingColumn(0))?.parse()?;
        let respawn_point: u8 = elements.get(10).ok_or(ParseError::MissingColumn(10))?.parse()?;
        Ok(Self {
            active: active == 1,
            ref_id: elements.get(1).ok_or(ParseError::MissingColumn(1))?.parse()?,
            code: elements.get(2).ok_or(ParseError::MissingColumn(2))?.to_string(),
            name_key: elements[4].to_owned(),
            npc_id: NonZeroU16::new(npc_id),
            spawn_region: (region as u16).into(),
            spawn_x: elements.get(6).ok_or(ParseError::MissingColumn(6))?.parse()?,
            spawn_y: elements.get(7).ok_or(ParseError::MissingColumn(7))?.parse()?,
            spawn_z: elements.get(8).ok_or(ParseError::MissingColumn(8))?.parse()?,
            respawn_point: respawn_point == 1,
        })
    }
}

pub struct TeleportLink {
    pub active: bool,
    pub source_id: u16,
    pub target_id: u16,
    pub cost: u64,
    pub division_level: u16,
    pub restrictions: [(i32, i32, i32); 5],
    pub bind_method: u8,
    pub runtime_method: u8,
}

impl TeleportLink {
    pub fn available(&self, level: u8, cap: u8) -> bool {
        self.in_service(cap) && self.fits_level(level)
    }

    /// Whether this server offers the way at all.
    pub fn in_service(&self, cap: u8) -> bool {
        self.active && self.bind_method == 0 && self.runtime_method <= 1 && self.division_level <= u16::from(cap)
    }

    pub fn fits_level(&self, level: u8) -> bool {
        self.restrictions.iter().all(|&(kind, min, max)| kind != 1 || (min..=max).contains(&i32::from(level)))
    }

    /// Restriction 1: the lowest and the highest level.
    pub fn levels(&self) -> Option<(i32, i32)> {
        self.restrictions.iter().find(|(kind, ..)| *kind == 1).map(|&(_, min, max)| (min, max))
    }

    /// Restriction 2. Inferred: the towns and fortresses have it and no ferry does, and the client
    /// says of a transport "Cannot teleport [...] (Can use a ferry)".
    pub fn forbids_transport(&self) -> bool {
        self.restrictions.iter().any(|(kind, ..)| *kind == 2)
    }

    /// Restriction 4: the item that opens this way. Only the gate to the peak of Mount Roc has one.
    pub fn key(&self) -> Option<u32> {
        self.restrictions.iter().find(|(kind, ..)| *kind == 4).and_then(|(_, item, _)| u32::try_from(*item).ok())
    }

    /// Restriction 6. Inferred: only that gate has it, and its text (00CD8548) refuses the
    /// missing key, the job suit and the level.
    pub fn forbids_suit(&self) -> bool {
        self.restrictions.iter().any(|(kind, ..)| *kind == 6)
    }
}

impl FromStr for TeleportLink {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let elements = s.split('\t').collect::<Vec<&str>>();

        let active: u8 = elements.get(0).ok_or(ParseError::MissingColumn(0))?.parse()?;
        let mut restrictions = [(0, 0, 0); 5];
        for (index, condition) in restrictions.iter_mut().enumerate() {
            let column = 6 + 3 * index;
            let read = |index: usize| -> Result<i32, ParseError> {
                Ok(elements.get(index).ok_or(ParseError::MissingColumn(index as u8))?.parse()?)
            };
            *condition = (read(column)?, read(column + 1)?, read(column + 2)?);
        }
        Ok(Self {
            active: active == 1,
            source_id: elements.get(1).ok_or(ParseError::MissingColumn(1))?.parse()?,
            target_id: elements.get(2).ok_or(ParseError::MissingColumn(2))?.parse()?,
            cost: elements.get(3).ok_or(ParseError::MissingColumn(3))?.parse()?,
            restrictions,
            bind_method: elements.get(4).ok_or(ParseError::MissingColumn(4))?.parse()?,
            runtime_method: elements.get(5).ok_or(ParseError::MissingColumn(5))?.parse()?,
            division_level: elements.get(21).ok_or(ParseError::MissingColumn(21))?.parse()?,
        })
    }
}

#[test]
fn ordinary_travel_keeps_npc_ids_separate_from_gate_and_destination_ids() {
    let ferry: TeleportLocation = "1\t3\tGATE_NPC_CH_FERRY\t2011\tSN_ZONE_21002\t24993\t560\t140\t1460\t200\t0\t0\t1".parse().unwrap();
    let town: TeleportLocation = "1\t1\tGATE_CH\t2094\tSN_ZONE_22001\t25000\t969\t0\t1369\t150\t1\t0\t1".parse().unwrap();
    assert_eq!(ferry.travel_npc(), Some(2011));
    assert_eq!(town.travel_npc(), None);
    let desert: TeleportLocation = "1\t357\tGATE_DIMENSIONAL_DESERT_TK\t44022\tx\t25480\t1809\t96\t1189\t150\t0\t0\t1".parse().unwrap();
    assert_eq!(desert.travel_npc(), Some(44022));
    assert_eq!(ferry.name_key, "SN_ZONE_21002");
    let mut route: TeleportLink = "1\t3\t4\t500\t0\t0\t1\t10\t99\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t1\t1".parse().unwrap();
    assert_eq!((route.source_id, route.target_id, route.cost), (ferry.ref_id, 4, 500));
    assert!(!route.available(9, 110));
    assert!(route.available(10, 110));
    assert!(!route.available(100, 110));
    assert!(!route.forbids_transport());
    route.restrictions[1] = (2, 0, 0);
    assert!(route.forbids_transport() && route.available(10, 110));
    assert!(route.key().is_none() && !route.forbids_suit());
    let peak: TeleportLink = "1\t160\t162\t0\t0\t0\t4\t24164\t0\t5\t24164\t0\t1\t80\t999\t6\t0\t0\t0\t0\t0\t91\t3".parse().unwrap();
    assert_eq!((peak.key(), peak.forbids_suit(), peak.forbids_transport()), (Some(24164), true, false));
    assert!(peak.fits_level(80) && !peak.fits_level(79));
    assert_eq!(peak.levels(), Some((80, 999)));
    route.runtime_method = 2;
    assert!(!route.available(10, 110) && !route.in_service(110) && route.fits_level(10));
}

impl TeleportLink {
    /// The price of this way. The list of the client shows 0 up to this level
    /// (00D25C65), like its repair window. It compares the highest level that
    /// the character ever had (009FB460).
    pub fn fare(&self, highest_level: u8) -> u64 {
        crate::itemdata::npc_repair_fee(highest_level, self.cost)
    }
}

#[test]
fn gates_are_free_up_to_the_level_that_the_client_knows() {
    let gate: TeleportLink = "1\t1\t2\t5000\t0\t0\t2\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t1\t0".parse().unwrap();
    assert_eq!([1, 20, 72, 73, 110].map(|level| gate.fare(level)), [0, 0, 0, 5000, 5000]);
}

pub struct TeleportBuilding {
    pub common: RefCommon,
    pub region: Region,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl FromStr for TeleportBuilding {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let elements = s.split('\t').collect::<Vec<&str>>();

        let region: i16 = elements.get(41).ok_or(ParseError::MissingColumn(41))?.parse()?;
        Ok(Self {
            common: RefCommon::from_columns(&elements)?,
            region: (region as u16).into(),
            x: elements.get(43).ok_or(ParseError::MissingColumn(43))?.parse()?,
            y: elements.get(44).ok_or(ParseError::MissingColumn(44))?.parse()?,
            z: elements.get(45).ok_or(ParseError::MissingColumn(45))?.parse()?,
        })
    }
}

impl DataEntry for TeleportBuilding {
    fn ref_id(&self) -> u32 {
        self.common.ref_id
    }

    fn code(&self) -> &str {
        &self.common.id
    }
}
