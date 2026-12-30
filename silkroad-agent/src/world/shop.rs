use std::collections::HashMap;

/// A 7034/08 quantity counts packages. A package can contain several units
/// and can debit both gold and more than one type of token.
#[derive(Debug)]
pub(crate) struct ShopOffer {
    pub item_id: u32,
    pub gold: u64,
    pub tokens: Vec<(u32, u64)>,
    pub units: u16,
    pub upgrade: u8,
    pub guild_points: u32,
    /// Points of an academy member. Paid in addition to the gold.
    pub honor_points: u32,
}

/// The guild recall scroll and the four crest items. The other goods for guild
/// points serve guild mercenaries and the fortress war, which do not exist here.
const GUILD_GOODS: [&str; 5] = ["9267", "9268", "9269", "9270", "9271"];

pub(super) type Catalog = HashMap<(u32, u8, u8), ShopOffer>;

pub(super) fn catalog() -> Catalog {
    let mut offers = package_catalog();
    // 1.696 leaves the Talisman of Exorcism cells empty at the grocer.
    // Keep the event packages in the source data, out of ordinary sales.
    offers.retain(|_, offer| offer.item_id != 33237);
    offers
}

fn package_catalog() -> Catalog {
    let mut result = Catalog::new();
    for line in include_str!("../../data/npc-shops-1696.tsv").lines().skip(1) {
        let cols = line.split('\t').collect::<Vec<_>>();
        assert_eq!(cols.len(), 10, "malformed NPC shop row: {line}");
        // The price policy of these goods asks for gold and guild points.
        let guild_points = cols[9].strip_prefix("-1:").filter(|_| GUILD_GOODS.contains(&cols[3]));
        // The storage keepers ask for gold and honor points.
        let honor_points = cols[9].strip_prefix("-1:").filter(|_| cols[5].starts_with("SN_TAB_HONOR"));
        let points = guild_points.or(honor_points);
        if cols[6] == "-1" && points.is_none() {
            // Unsupported currencies and item encodings are never gold purchases.
            continue;
        }
        let npc = cols[0].parse::<u32>().unwrap();
        let tab = cols[1].parse::<u8>().unwrap();
        let slot = cols[2].parse::<u8>().unwrap();
        let mut offer = ShopOffer {
            item_id: cols[3].parse().unwrap(),
            gold: 0,
            tokens: Vec::new(),
            units: cols[7].parse().unwrap(),
            upgrade: cols[8].parse().unwrap(),
            guild_points: guild_points.map_or(0, |points| points.parse().unwrap()),
            honor_points: honor_points.map_or(0, |points| points.parse().unwrap()),
        };
        let cost = cols[4].parse::<u64>().unwrap();
        let currency = if points.is_some() { 0 } else { cols[6].parse::<u32>().unwrap() };
        if currency == 0 {
            offer.gold = cost;
        } else {
            offer.tokens.push((currency, cost));
        }
        if cols[9] != "-" && points.is_none() {
            for extra in cols[9].split(',') {
                let (id, value) = extra.split_once(':').unwrap();
                offer.tokens.push((id.parse().unwrap(), value.parse().unwrap()));
            }
        }
        assert!(offer.units > 0 && cost > 0);
        assert!(offer.tokens.iter().all(|&(id, value)| id > 0 && value > 0));
        assert!(
            result.insert((npc, tab, slot), offer).is_none(),
            "duplicate NPC shop slot: {line}"
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jinjin_alchemy_matches_the_eighteen_visible_slots() {
        let stock = catalog();
        assert_eq!(stock.keys().filter(|&&(npc, tab, _)| npc == 2008 && tab == 2).count(), 18);
        assert_eq!(stock[&(2008, 2, 17)].item_id, 26607);
        assert!(!stock.contains_key(&(2008, 2, 18)));
        // The same package at other grocers has not been checked in-game.
        assert_eq!(stock[&(7498, 2, 18)].item_id, 44094);
    }

    #[test]
    fn grocery_stock_excludes_unavailable_talismans_without_shifting_slots() {
        let stock = catalog();
        for (key, offer) in package_catalog() {
            assert_eq!(stock.contains_key(&key), offer.item_id != 33237, "{key:?}");
        }
        for npc in [2008, 7498] {
            for (slot, item) in [(0, 61), (1, 2198), (2, 39738), (3, 40761)] {
                assert_eq!(stock[&(npc, 1, slot)].item_id, item);
            }
            for slot in 4..=7 {
                assert!(!stock.contains_key(&(npc, 1, slot)), "NPC {npc}, slot {slot}");
            }
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn merchant_catalog_matches_packed_items() {
        use silkroad_definitions::type_id::{ObjectItem, ObjectType};
        let items = crate::world::packed_test_items();
        let catalog = catalog();
        let scroll = items.find_id(9267).unwrap();
        assert!(scroll.common.type_id == silkroad_definitions::TypeId(3, 3, 12, 3));
        assert_eq!(scroll.params[..3], [3_600_000, 30_000, 5]);
        for (key, offer) in &catalog {
            let product = items.find_id(offer.item_id).unwrap();
            assert!(product.common.service);
            let kind = ObjectType::from_type_id(&product.common.type_id);
            assert!(
                matches!(kind, Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Consumable(_))))
                    // Transport scrolls.
                    || product.common.type_id == silkroad_definitions::TypeId(3, 2, 1, 4),
                "invalid product {} at {key:?}",
                product.common.id
            );
            assert!(offer.units <= product.max_stack_size);
            for &(id, _) in &offer.tokens {
                let token = items.find_id(id).unwrap();
                assert!(token.common.service);
                assert!(matches!(
                    ObjectType::from_type_id(&token.common.type_id),
                    Some(ObjectType::Item(ObjectItem::Consumable(_)))
                ));
            }
        }
    }

    #[test]
    fn merchant_catalog_preserves_slots_and_package_costs() {
        let catalog = package_catalog();
        // Eight guild managers sell the recall scroll and four crest items besides the
        // goods for gold and tokens. Nine storage keepers sell honor goods.
        let honor = |offer: &&ShopOffer| offer.honor_points > 0;
        assert_eq!(catalog.values().filter(honor).count(), 9 * 31 + 7);
        assert_eq!(catalog.len(), 5800 + 8 + 32 + 9 * 31 + 7 + 4);
        // The titles of the survival arena.
        assert_eq!(catalog[&(41224, 0, 0)].tokens, [(41309, 280)]);
        assert_eq!(catalog[&(41224, 0, 3)].tokens, [(41310, 340)]);
        let sword = &catalog[&(2013, 0, 0)];
        assert_eq!((sword.item_id, sword.gold, sword.honor_points), (19617, 2_700_000, 1000));
        assert!(sword.tokens.is_empty() && sword.guild_points == 0);
        let crest = &catalog[&(2021, 0, 0)];
        assert_eq!((crest.item_id, crest.gold, crest.guild_points), (9268, 1_000_000, 20_000));
        let scroll = &catalog[&(2021, 1, 0)];
        assert_eq!((scroll.item_id, scroll.gold, scroll.guild_points), (9267, 100_000, 1_000));
        assert!(scroll.tokens.is_empty());
        assert!(!catalog.contains_key(&(2021, 1, 1)), "mercenary goods stay out");
        for (tab, first) in [(2, 38417), (3, 38423), (4, 38429), (5, 38498)] {
            assert_eq!(catalog[&(2009, tab, 0)].item_id, first);
            assert!((0..24).all(|slot| catalog.contains_key(&(2009, tab, slot))));
        }
        let gold = &catalog[&(2008, 1, 4)];
        assert_eq!((gold.item_id, gold.units, gold.gold), (33237, 100, 1000));
        let token = &catalog[&(2008, 1, 7)];
        assert_eq!((token.item_id, token.units, token.gold), (33237, 100, 0));
        assert_eq!(token.tokens, [(38989, 1)]);
        let mixed = &catalog[&(26771, 0, 12)];
        assert_eq!((mixed.item_id, mixed.units, mixed.gold), (25521, 1, 3_547_000));
        assert_eq!(mixed.tokens, [(24859, 13), (24860, 5)]);
    }
}
