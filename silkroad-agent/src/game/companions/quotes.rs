//! The client consumes absolute prices, indexed by item ID. Only the wire
//! format and item/catalog IDs are verified. These gold amounts are estimates
//! for local testing on a 10,000-gold purchase, not Joymax server data.
use crate::game::jobs::BUYER_OF_STOLEN_GOODS;
use silkroad_protocol::companions::{SpecialtyQuote, SpecialtyQuotes};

// Nominal regions. In the installed Media, refmappingshopgroup directs both
// CA and SD to STORE_SD_SPECIALTY. Quote both sets as local in either shop.
// The client identifies cargo by item ID, not the town that sold it.
const TOWNS: [(u32, [u32; 4]); 7] = [
    (42907, [43102, 43103, 43104, 43105]), // Jangan
    (42909, [43106, 43107, 43108, 43109]), // Donwhang
    (42910, [43110, 43111, 43112, 43113]), // Hotan
    (42911, [43114, 43151, 43152, 43153]), // Samarkand
    (42908, [43119, 43120, 43121, 43122]), // Constantinople
    (42912, [43115, 43116, 43117, 43118]), // Alexandria
    (42913, [43123, 43124, 43125, 43126]), // Arabia
];

// Origin rows, destination columns in TOWNS order. Fixed, symmetric estimates.
// SROCodex trade-run ratios for Jangan to Donwhang, Hotan and Samarkand
// use the installed 10,000 gold base. Other routes remain local estimates.
// Preserve the existing 5,000 buyback at origin and the stolen-goods fence.
const BUYBACK: u32 = 5000;
#[rustfmt::skip]
const ESTIMATES: [[u32; 7]; 7] = [
    [BUYBACK, 18800, 30200, 45300, 34400, 45300, 32300],
    [18800, BUYBACK, 11600, 18600, 31400, 18600, 29400],
    [30200, 11600, BUYBACK, 13500, 27000, 13500, 25400],
    [45300, 18600, 13500, BUYBACK, 15900, BUYBACK, 15000],
    [34400, 31400, 27000, 15900, BUYBACK, 15900, 14500],
    [45300, 18600, 13500, BUYBACK, 15900, BUYBACK, 15000],
    [32300, 29400, 25400, 15000, 14500, 15000, BUYBACK],
];

fn unit_gold(shop: u32, origin: usize) -> Option<u32> {
    if shop == BUYER_OF_STOLEN_GOODS {
        return Some(BUYBACK);
    }
    let destination = TOWNS.iter().position(|(catalog, _)| *catalog == shop)?;
    Some(ESTIMATES[origin][destination])
}

pub(super) fn price(shop: u32, item_id: u32) -> Option<u32> {
    let origin = TOWNS.iter().position(|(_, goods)| goods.contains(&item_id))?;
    unit_gold(shop, origin)
}

/// The native cache upserts, so overwrite every entry even when returning
/// to the origin or opening the fence after visiting a different merchant.
pub(in crate::game) fn specialty_quotes(shop: u32) -> Option<SpecialtyQuotes> {
    let mut quotes = Vec::with_capacity(TOWNS.len() * 4);
    for (origin, (_, goods)) in TOWNS.iter().enumerate() {
        let unit_gold = unit_gold(shop, origin)?;
        quotes.extend(goods.iter().map(|&item_id| SpecialtyQuote { item_id, unit_gold }));
    }
    Some(SpecialtyQuotes { quotes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_quotes_replace_all_cached_goods_at_each_destination() {
        let mut routes = 0;
        for (to, &(destination, _)) in TOWNS.iter().enumerate() {
            let rows = specialty_quotes(destination).unwrap().quotes;
            assert_eq!(rows.len(), 28);
            for (from, &(source, goods)) in TOWNS.iter().enumerate() {
                for id in goods {
                    let mut matches = rows.iter().filter(|q| q.item_id == id);
                    let gold = matches.next().unwrap().unit_gold;
                    assert!(matches.next().is_none());
                    assert_eq!(price(destination, id), Some(gold));
                    assert_eq!(gold, ESTIMATES[to][from]);
                    if source == destination || matches!((source, destination), (42911, 42912) | (42912, 42911)) {
                        assert_eq!(gold, 5000);
                    } else {
                        assert!(gold > 10000);
                    }
                }
                routes += usize::from(source != destination);
            }
        }
        assert_eq!(routes, 42);
        assert_eq!(price(42909, 43102), Some(18800));
        assert_eq!(price(42907, 43110), Some(30200));
        assert_eq!(price(42907, 43153), Some(45300));
        // CA actually sells SD goods. Returning from either shop must pay the CA rate.
        assert_eq!(price(42907, 43115), Some(45300));
        assert_eq!(price(42909, 99999), None);
        assert_eq!(price(2059, 43102), None);
        assert!(specialty_quotes(42905).is_none());
        let fence = specialty_quotes(BUYER_OF_STOLEN_GOODS).unwrap();
        assert_eq!(fence.quotes.len(), 28);
        assert!(fence.quotes.iter().all(|q| q.unit_gold == 5000));
    }
}
