//! The four active fortresses of the 1.696 files. The numbers come from
//! siegefortress.txt, gameworlddata.txt, teleportdata.txt and column 56 of the
//! character data. The regions are read from refregion.txt at the start.
use crate::config::FortressOwners;
use pk2_sync::sync::readonly::Pk2;
use silkroad_definitions::Region;
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::OnceLock;

pub(crate) struct Fortress {
    pub(crate) id: u32,
    pub(crate) world: u16,
    area: &'static str,
    /// Takes the applications in a town.
    pub(super) official: u32,
    /// For the attackers.
    pub(super) fee: u64,
    /// The most people inside during the war, and the most guilds that apply.
    pub(super) people: usize,
    pub(super) guilds: i64,
    /// Gates in the field.
    outside: &'static [u16],
    /// Gates inside. The first one is where 705D leads.
    inside: &'static [u16],
    /// Shops that collect taxes. Trade goods, ferries and gates are not taxed yet.
    shops: &'static [u32],
}

pub(crate) const FORTRESSES: [Fortress; 4] = [
    Fortress {
        id: 1,
        world: 2,
        area: "FORT_JA_AREA",
        official: 19520,
        fee: 5_000_000,
        people: 300,
        guilds: 30,
        outside: &[46, 47, 48],
        inside: &[49, 50, 51],
        shops: &[2003, 2004, 2005, 2008],
    },
    Fortress {
        id: 3,
        world: 4,
        area: "FORT_HT_AREA",
        official: 22456,
        fee: 5_000_000,
        people: 300,
        guilds: 30,
        outside: &[150, 151, 152],
        inside: &[153, 154, 155, 156],
        shops: &[2072, 2073, 2074, 2075],
    },
    Fortress {
        id: 4,
        world: 5,
        area: "FORT_CT_AREA",
        official: 22461,
        fee: 5_000_000,
        people: 300,
        guilds: 30,
        outside: &[250, 257, 258],
        inside: &[251, 252, 253],
        shops: &[7495, 7496, 7497, 7498],
    },
    // Only ferries and a dealer of trade goods pay taxes to it.
    Fortress {
        id: 6,
        world: 7,
        area: "FORT_BJ_AREA",
        official: 44021,
        fee: 2_500_000,
        people: 200,
        guilds: 15,
        outside: &[142, 143],
        inside: &[144, 145, 146],
        shops: &[],
    },
];

impl Fortress {
    pub(crate) fn return_gate(&self) -> u16 {
        self.inside[0]
    }

    /// Where the dead and the losers of a conquest go.
    pub(super) fn field_gate(&self) -> u16 {
        self.outside[0]
    }

    pub(super) fn first_owner<'a>(&self, owners: &'a FortressOwners) -> Option<&'a str> {
        match self.id {
            1 => &owners.jangan,
            3 => &owners.hotan,
            4 => &owners.constantinople,
            _ => &owners.bandit,
        }
        .as_deref()
    }
}

/// Region to fortress. Empty while the switch is off.
static REGIONS: OnceLock<HashMap<u16, u32>> = OnceLock::new();

pub(crate) fn load(media: &Pk2<impl Read + Seek>) -> std::io::Result<()> {
    let mut raw = Vec::new();
    media.open_file("/server_dep/silkroad/textdata/refregion.txt")?.read_to_end(&mut raw)?;
    let wide: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    let _ = REGIONS.set(regions(&String::from_utf16_lossy(&wide)));
    Ok(())
}

pub(super) fn regions(text: &str) -> HashMap<u16, u32> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let region = columns.next()?.trim().parse::<i16>().ok()?;
            let area = columns.nth(2)?.trim();
            Some((region as u16, FORTRESSES.iter().find(|fortress| fortress.area == area)?.id))
        })
        .collect()
}

pub(crate) fn get(id: u32) -> Option<&'static Fortress> {
    FORTRESSES.iter().find(|fortress| fortress.id == id)
}

pub(super) fn official(ref_id: u32) -> Option<&'static Fortress> {
    FORTRESSES.iter().find(|fortress| fortress.official == ref_id)
}

/// The fortress of `STRUCTURE_GATE_PULLEY_BJ_01` is `FORT_BJ_AREA`.
pub(super) fn of_pulley(code: &str) -> Option<&'static Fortress> {
    let place = code.strip_prefix("STRUCTURE_GATE_PULLEY_")?.get(..2)?;
    FORTRESSES.iter().find(|fortress| fortress.area.get(5..7) == Some(place))
}

/// The fortress that this region is inside of.
pub(crate) fn at(region: Region) -> Option<&'static Fortress> {
    get(*REGIONS.get()?.get(&region.id())?)
}

pub(crate) fn world_at(region: Region) -> Option<u16> {
    at(region).map(|fortress| fortress.world)
}

/// Gates of a fortress exist only while the switch is on.
pub(crate) fn is_gate(gate: u16) -> bool {
    REGIONS.get().is_some()
        && FORTRESSES.iter().any(|fortress| fortress.outside.contains(&gate) || fortress.inside.contains(&gate))
}

/// The fortress that somebody enters through this destination.
pub(crate) fn entered_by(gate: u32) -> Option<&'static Fortress> {
    let gate = u16::try_from(gate).ok()?;
    FORTRESSES.iter().find(|fortress| fortress.inside.contains(&gate))
}

pub(crate) fn taxed_by(shop: u32) -> Option<&'static Fortress> {
    FORTRESSES.iter().find(|fortress| fortress.shops.contains(&shop))
}

#[cfg(test)]
pub(in crate::game) fn set_regions_for_test() {
    let _ = REGIONS.set(HashMap::from([(17221, 1), (17990, 1), (14661, 3), (17486, 6), (17487, 6), (17488, 6), (17230, 6)]));
}
