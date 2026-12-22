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
}

pub(super) type Catalog = HashMap<(u32, u8, u8), ShopOffer>;

pub(super) fn catalog() -> Catalog {
    let mut result = Catalog::new();
    for line in include_str!("../../data/npc-shops-1696.tsv").lines().skip(1) {
        let cols = line.split('\t').collect::<Vec<_>>();
        assert_eq!(cols.len(), 10, "malformed NPC shop row: {line}");
        if cols[6] == "-1" {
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
        };
        let cost = cols[4].parse::<u64>().unwrap();
        let currency = cols[6].parse::<u32>().unwrap();
        if currency == 0 {
            offer.gold = cost;
        } else {
            offer.tokens.push((currency, cost));
        }
        if cols[9] != "-" {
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
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn merchant_catalog_matches_packed_items() {
        use pk2_sync::sync::readonly::Pk2;
        use silkroad_data::itemdata::load_item_map;
        use silkroad_definitions::type_id::{ObjectItem, ObjectType};

        let file = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        let archive = Pk2::open_readonly(file, crate::world::BLOWFISH_KEY).unwrap();
        let items = load_item_map(&archive).unwrap();
        let catalog = catalog();
        for (key, offer) in &catalog {
            let product = items.find_id(offer.item_id).unwrap();
            assert!(product.common.service);
            let kind = ObjectType::from_type_id(&product.common.type_id);
            assert!(
                matches!(kind, Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Consumable(_)))),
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
        let catalog = catalog();
        assert_eq!(catalog.len(), 5224);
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
