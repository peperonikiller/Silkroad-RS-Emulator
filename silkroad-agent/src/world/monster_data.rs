use silkroad_definitions::Region;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

type NestKey = (u32, u16, u32, u32, u32);

#[derive(Clone, Copy)]
pub(crate) struct NestRules {
    pub radius: f32,
    pub generation_radius: f32,
    pub sight: f32,
    pub proactive: bool,
    pub trace: f32,
    pub champion_percent: u8,
    pub champion_sight: Option<f32>,
    pub respawn_seconds: (u64, u64),
}

pub(crate) fn nest_key(id: u32, region: u16, x: f32, y: f32, z: f32) -> NestKey {
    // Target text stores decimal coordinates. Match at the precision of the
    // source export while keeping separate rows for distinct spawn centers.
    let coordinate = |value: f32| (value * 100.0).round() as i32 as u32;
    (id, region, coordinate(x), coordinate(y), coordinate(z))
}

pub(crate) fn nest_rules() -> HashMap<NestKey, NestRules> {
    include_str!("../../data/mob-nests-1696.tsv")
        .lines()
        .map(|line| {
            let row: Vec<_> = line.split('\t').collect();
            let key = nest_key(
                row[0].parse().unwrap(),
                row[1].parse().unwrap(),
                row[2].parse().unwrap(),
                row[3].parse().unwrap(),
                row[4].parse().unwrap(),
            );
            (
                key,
                NestRules {
                    radius: row[5].parse().unwrap(),
                    generation_radius: row[6].parse().unwrap(),
                    sight: row[7].parse().unwrap(),
                    // Verified in SILKROAD_R_SHARD Tab_RefTactics: btAggressType 0 = Aggressive (e.g. Tiger/Yeoha/Champions),
                    // 1 = Passive (e.g. Mangyang/Big-Eyed Ghost/Water Ghost).
                    proactive: row[8] == "0",
                    trace: row[9].parse().unwrap(),
                    champion_percent: row[10].parse().unwrap(),
                    champion_sight: row
                        .get(13)
                        .map(|range| if row[14] == "0" { range.parse().unwrap() } else { 0.0 }),
                    respawn_seconds: (row[11].parse().unwrap(), row[12].parse().unwrap()),
                },
            )
        })
        .collect()
}

/// The name of the town in the client's data, such as `Town_Jangan`.
pub(crate) fn town_name(region: Region) -> Option<&'static str> {
    static NAMES: OnceLock<HashMap<u16, &str>> = OnceLock::new();
    NAMES
        .get_or_init(|| {
            include_str!("../../data/town-regions-1696.tsv")
                .lines()
                .map(|line| line.split_once('\t').unwrap())
                .map(|(region, name)| (region.parse().unwrap(), name.trim()))
                .collect()
        })
        .get(&region.id())
        .copied()
}

/// The text of `refregion.txt`: one region per line, with its area in the fourth column.
pub(crate) fn region_table(
    media: &pk2_sync::sync::readonly::Pk2<impl std::io::Read + std::io::Seek>,
) -> std::io::Result<String> {
    use std::io::Read;
    let mut raw = Vec::new();
    media.open_file("/server_dep/silkroad/textdata/refregion.txt")?.read_to_end(&mut raw)?;
    let wide: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    Ok(String::from_utf16_lossy(&wide))
}

/// Every region of `refregion.txt` with the name of its area.
pub(crate) fn region_areas(table: &str) -> impl Iterator<Item = (u16, &str)> {
    table.trim_start_matches('\u{feff}').lines().filter_map(|line| {
        let mut columns = line.split('\t').map(str::trim);
        let region = columns.next()?.parse::<i16>().ok()? as u16;
        Some((region, columns.nth(2)?))
    })
}

pub(crate) fn is_town(region: Region) -> bool {
    static TOWNS: OnceLock<HashSet<u16>> = OnceLock::new();
    TOWNS
        .get_or_init(|| {
            include_str!("../../data/town-regions-1696.tsv")
                .lines()
                .map(|line| line.split_once('\t').unwrap().0.parse().unwrap())
                .collect()
        })
        .contains(&region.id())
}
