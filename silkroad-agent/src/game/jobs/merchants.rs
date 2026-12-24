//! The merchants of the job trade. The client has their models, names and shop
//! windows, but its position file (npcpos.txt) places none of them. Local
//! choice: each stands beside the merchant whose part it took over.
use crate::ext::Navmesh;
use cgmath::Vector2;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_game_base::{GlobalLocation, LocalLocation, LocalPosition};

const HUNTER_TRADER: u32 = 42_905;
const THIEF_TRADER: u32 = 42_906;

/// The merchant that is missing, and the one that the client places.
const BESIDE: [(u32, u32); 24] = [
    // Trade goods, beside the former goods merchant of the same town.
    (42_907, 2010),
    (42_908, 7500),
    (42_909, 2059),
    (42_910, 2077),
    (42_911, 7535),
    (42_912, 26_737),
    (42_913, 40_470),
    // Transports for hunters, beside the ones with the hunter menu.
    (HUNTER_TRADER, 35_148),
    (HUNTER_TRADER, 35_149),
    (HUNTER_TRADER, 35_150),
    (HUNTER_TRADER, 35_151),
    (HUNTER_TRADER, 35_152),
    (HUNTER_TRADER, 39_624),
    (HUNTER_TRADER, 41_123),
    // Transports for thieves, beside the ones with the thief menu.
    (THIEF_TRADER, 35_153),
    (THIEF_TRADER, 35_154),
    (THIEF_TRADER, 35_155),
    (THIEF_TRADER, 35_156),
    (THIEF_TRADER, 35_157),
    (THIEF_TRADER, 39_625),
    (THIEF_TRADER, 41_124),
    // The buyer of stolen goods, beside the merchants of the thief dens.
    (super::BUYER_OF_STOLEN_GOODS, 2177),
    (super::BUYER_OF_STOLEN_GOODS, 26_761),
    (super::BUYER_OF_STOLEN_GOODS, 40_468),
];

/// Local choices: close enough to be found, far enough to be clicked.
const DISTANCES: [f32; 3] = [40.0, 60.0, 25.0];
const ELBOW_ROOM: f32 = 20.0;

/// Add every merchant that has no place of its own yet. Without robbery there
/// are no stolen goods and nobody who buys them.
pub(crate) fn place(npcs: &mut Vec<NpcPosition>, navmesh: &Navmesh, robbery: bool) {
    let placed: Vec<u32> = npcs.iter().map(|npc| npc.npc_id).collect();
    for (merchant, neighbour) in BESIDE.into_iter().filter(|(merchant, _)| !placed.contains(merchant)) {
        if merchant == super::BUYER_OF_STOLEN_GOODS && !robbery {
            continue;
        }
        let Some(anchor) = npcs.iter().find(|npc| npc.npc_id == neighbour) else { continue };
        match spot(npcs, anchor, navmesh) {
            Some((region, position)) => npcs.push(NpcPosition { npc_id: merchant, region, x: position[0], y: position[1], z: position[2] }),
            None => tracing::warn!(merchant, neighbour, "No room for a merchant"),
        }
    }
}

/// A free place that can be walked to from the neighbour, on the same height if
/// there is one: a platform ends sooner than its neighbour expects.
fn spot(npcs: &[NpcPosition], anchor: &NpcPosition, navmesh: &Navmesh) -> Option<(u16, [f32; 3])> {
    let global = |npc: &NpcPosition| {
        LocalPosition(npc.region.into(), cgmath::Vector3::new(npc.x, npc.y, npc.z)).to_global().to_location()
    };
    let from = global(anchor);
    let near: Vec<_> = npcs.iter().map(global).filter(|other| distance(*other, from) < 200.0).collect();
    DISTANCES
        .into_iter()
        .flat_map(|reach| (0..8).map(move |step| (reach, step as f32 * std::f32::consts::FRAC_PI_4)))
        .filter_map(|(reach, angle)| {
            let to = GlobalLocation(from.0 + Vector2::new(angle.cos(), angle.sin()) * reach);
            let free = near.iter().all(|other| distance(*other, to) >= ELBOW_ROOM);
            let height = navmesh.walkable_height_near(to, anchor.y).filter(|height| (height - anchor.y).abs() < 20.0)?;
            let LocalLocation(region, local) = to.to_local();
            (free && navmesh.clear_segment(from, to, |_| true)).then_some((region.id(), [local.x, height, local.y]))
        })
        // The first of equal ones wins.
        .min_by_key(|(_, place)| (place[1] - anchor.y).abs() as u32 / 3)
}

fn distance(a: GlobalLocation, b: GlobalLocation) -> f32 {
    (a.0.x - b.0.x).hypot(a.0.y - b.0.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every merchant finds a place in the real world and has something to do.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it"]
    fn every_merchant_of_the_trade_finds_room() {
        use crate::world::{WorldData, BLOWFISH_KEY};
        use pk2_sync::sync::readonly::Pk2;
        let media = std::path::PathBuf::from(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap());
        let data = Pk2::open_readonly(media.with_file_name("Data.pk2"), BLOWFISH_KEY).unwrap();
        let media = Pk2::open_readonly(media, BLOWFISH_KEY).unwrap();
        WorldData::load_data_from(&media).unwrap();
        let mut npcs = NpcPosition::from(&media).unwrap();
        let before = npcs.len();
        assert!(BESIDE.iter().all(|(merchant, _)| npcs.iter().all(|npc| npc.npc_id != *merchant)));
        let regions: Vec<u16> =
            BESIDE.iter().map(|(_, id)| npcs.iter().find(|npc| npc.npc_id == *id).unwrap().region).collect();
        let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |region| {
            regions.iter().any(|id| {
                let (dx, dz) = ((region.id() & 0xFF).abs_diff(id & 0xFF), (region.id() >> 8).abs_diff(id >> 8));
                dx <= 1 && dz <= 1
            })
        })
        .unwrap();
        place(&mut npcs, &navmesh.into(), true);
        for npc in &npcs[before..] {
            println!("{} {} {:.0} {:.0} {:.0}", npc.npc_id, npc.region, npc.x, npc.y, npc.z);
            assert!(WorldData::characters().find_id(npc.npc_id).unwrap().common.service);
            assert!(WorldData::has_npc_shop(npc.npc_id));
        }
        assert_eq!(npcs.len(), before + BESIDE.len());
    }
}
