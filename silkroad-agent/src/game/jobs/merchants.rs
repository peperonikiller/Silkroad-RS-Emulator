//! An existing NPC keeps its entity, target UID, position and dialogue. The
//! client selects a shop from the model reference sent to each viewer.
use silkroad_protocol::world::JobType;

fn specialty(npc: u32) -> Option<u32> {
    Some(match npc {
        2010 => 42_907,
        7500 => 42_908,
        2059 => 42_909,
        2077 => 42_910,
        7535 => 42_911,
        26_737 => 42_912,
        40_470 => 42_913,
        _ => return None,
    })
}

fn stolen_goods(npc: u32) -> bool {
    matches!(npc, 2177 | 26_761 | 40_468)
}

pub(crate) fn additional_shop(npc: u32, robbery: bool) -> bool {
    specialty(npc).is_some() || (robbery && stolen_goods(npc))
}

/// A specialty dealer or fence has no ordinary shop. Do not offer an empty
/// or opposing shop, and apply the same decision to direct talk requests.
pub(crate) fn menu(mask: u64, npc: u32, side: Option<JobType>, robbery: bool) -> u64 {
    if additional_shop(npc, robbery) && catalog(npc, side, robbery) == npc {
        mask & !(1 << silkroad_protocol::world::NPC_MENU_BIT_SHOP)
    } else {
        mask
    }
}

/// Use the same catalog for the client view and the authoritative transaction.
/// Undressed players retain the native outfit shop. Trader is a goods service,
/// not a third selectable career in the 1.696 character record.
pub(crate) fn catalog(npc: u32, side: Option<JobType>, _robbery: bool) -> u32 {
    match (side, npc) {
        (Some(JobType::Hunter), 35_148..=35_152 | 39_624 | 41_123) => 42_905,
        (Some(JobType::Thief), 35_153..=35_157 | 39_625 | 41_124) => 42_906,
        _ => npc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_existing_merchant_has_one_catalog_per_outfit() {
        let hunter = Some(JobType::Hunter);
        let thief = Some(JobType::Thief);
        for (npc, side, other, shop) in [
            (35_148, hunter, thief, 42_905), (35_153, thief, hunter, 42_906),
            (2010, hunter, thief, 2010), (2177, thief, hunter, 2177),
        ] {
            assert_eq!(catalog(npc, None, true), npc);
            assert_eq!(catalog(npc, other, true), npc);
            assert_eq!(catalog(npc, side, true), shop);
        }
        let shop = 1 << silkroad_protocol::world::NPC_MENU_BIT_SHOP;
        assert_eq!(menu(5 | shop, 2010, None, true), 5);
        assert_eq!(menu(5 | shop, 2010, thief, true), 5);
        assert_eq!(menu(5 | shop, 2010, hunter, true), 5);
        assert_eq!(menu(5 | shop, 2177, thief, true), 5);
        assert_eq!(menu(5 | shop, 35_148, None, true), 5 | shop);
        assert_eq!(catalog(2177, thief, false), 2177);
        assert_eq!(catalog(2010, thief, false), 2010);
        assert_eq!(catalog(2003, hunter, true), 2003);
    }

    #[test]
    #[ignore = "requires local 1.696 Media.pk2"]
    fn existing_merchants_have_positions_and_native_shop_groups() {
        use crate::world::{WorldData, BLOWFISH_KEY};
        use silkroad_data::npc_pos::NpcPosition;
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), BLOWFISH_KEY,
        ).unwrap();
        WorldData::load_data_from(&media).unwrap();
        let positions = NpcPosition::from(&media).unwrap();
        for (id, region) in [(2046,24999), (7522,26704), (2177,24758)] {
            assert!(positions.iter().any(|p| p.npc_id == id && p.region == region));
        }
        assert_eq!(WorldData::teleports()[&34].travel_npc(), Some(7522));
        assert_eq!(WorldData::teleports()[&8].spawn_region.id(), 24758);
        assert!(WorldData::gate_links().iter().any(|l| l.source_id == 34 && l.target_id == 8
            && l.in_service(140) && l.forbids_transport() && !l.forbids_suit()));
        assert_eq!(WorldData::items().find_id(2128).unwrap().common.id, "ITEM_ETC_SCROLL_RETURN_THIEFDEN_01");
        // Hotan and Jangan each contain one trader, one smuggler and
        // one specialty seller. Catalog models have no town placement.
        for (id, region) in [(35148,25000), (35153,24999), (2010,25000),
                             (35152,23687), (35157,23431), (2077,23687)] {
            let regions: Vec<_> = positions.iter().filter(|p| p.npc_id == id).map(|p| p.region).collect();
            assert_eq!(regions, [region], "merchant {id}");
        }
        let mut routes = 0;
        for pos in &positions {
            for side in [JobType::Hunter, JobType::Thief] {
                let shop = catalog(pos.npc_id, Some(side), true);
                if shop != pos.npc_id {
                    assert!(WorldData::has_npc_shop(shop), "{shop}");
                    assert!(positions.iter().all(|other| other.npc_id != shop));
                    routes += 1;
                }
            }
        }
        assert_eq!(routes, 14);
    }
}
