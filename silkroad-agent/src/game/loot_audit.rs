use super::*;
use rand::{rngs::StdRng, RngExt, SeedableRng};
use silkroad_data::itemdata::RefItemRarity;
use silkroad_definitions::rarity::EntityRarityType;
use std::collections::BTreeSet;

// Force chances and alternate the two equipment branches for coverage. The
// branch probe measures eligibility only, never the natural drop frequency.
struct Probe {
    rng: StdRng,
    seal: bool,
}
impl silkroad_loot::LootRandom for Probe {
    fn below(&mut self, bound: u64) -> u64 {
        if bound == 1000 {
            return if self.seal { 999 } else { 0 };
        }
        self.rng.random_range(0..bound)
    }
    fn probability(&mut self, p: f64) -> bool {
        p > 0.0
    }
    fn range(&mut self, min: u32, max: u32) -> u32 {
        self.rng.random_range(min..=max)
    }
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2; optional SILKROAD_AUDIT_LOOT directory"]
fn unique_drop_audit() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    let monsters = Box::leak(Box::new(
        silkroad_data::characterdata::load_character_map(&media).unwrap(),
    ));
    let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
    let dir = std::env::var_os("SILKROAD_AUDIT_LOOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot"));
    let tables = LootResource::new(
        LootTables::load_and_compile(&dir, 1.0, crate::world::packed_test_items(), monsters, gold).unwrap(),
    );
    let mut probe = Probe {
        rng: StdRng::seed_from_u64(1696),
        seal: false,
    };
    let verbose = std::env::var_os("SILKROAD_AUDIT_VERBOSE").is_some();
    let mut total = 0;
    let mut no_plan = 0;
    let mut no_gear = 0;
    let mut checked = 0;
    let mut missing = Vec::new();
    for m in monsters
        .iter()
        .filter(|m| m.common.service && m.common.id.starts_with("MOB_"))
    {
        let id = m.common.ref_id;
        let named = match id {
            1954 | 5871 | 14778 | 1982 | 2002 | 3810 | 3875 | 14839 | 3877 => true, // field & raid
            32767..=32770 | 26681 | 26683 | 32816 | 32817 => true,                  // temple and treasure boxes
            33626..=33633 | 33648..=33655 => true,                                  // Ghost Sereness
            42389 | 40779 => true,                                                  // Shadow Cerberus and Special Roc
            _ => false,
        };
        let unique = matches!(m.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2);
        if unique {
            total += 1;
            no_plan += usize::from(!tables.has_plan(id));
        }
        if named {
            checked += 1;
        }
        let add = m.common.id == "MOB_CH_TIGER";
        if !named && !unique && !add {
            continue;
        }
        let mut kinds = vec![m.rarity];
        if add {
            for kind in [
                EntityRarityType::Champion,
                EntityRarityType::Giant,
                EntityRarityType::Elite,
            ] {
                kinds.push(EntityRarity::new(false, kind));
            }
        }
        for rarity in kinds {
            let mut degrees = [BTreeSet::new(), BTreeSet::new()];
            let mut seals = BTreeSet::new();
            let mut other = BTreeSet::new();
            let mut plus = BTreeSet::new();
            let mut bundles = 0;
            let full = named || add || m.level == 140;
            for i in 0..if full { 1024 } else { 2 } {
                probe.seal = i % 2 != 0;
                let drops = tables.0.generate(id, rarity, &mut probe);
                assert!(drops.len() <= 128);
                let mut roc_pieces = 0;
                let mut gold_count = 0;
                let mut silver = 0;
                let mut gold_coins = 0;
                let mut cards = 0;
                for item in drops {
                    let code = &item.reference.common.id;
                    match item.type_data {
                        ItemTypeData::Equipment { .. } => {
                            // Check the exceptions independently, without counting them
                            // as evidence of ordinary equipment eligibility.
                            if code.starts_with("ITEM_PET2_EQUIP_") {
                                assert_eq!(crate::comp::inventory::PlayerInventory::uses_equipment_data(item.reference), Some(true));
                                continue;
                            }
                            if code.starts_with("ITEM_ROC_") {
                                assert_eq!(m.common.id, "MOB_RM_ROC");
                                roc_pieces += 1;
                                continue;
                            }
                            if code.contains("_SET_") || item.reference.combat.degree() > 11 {
                                let jupiter = matches!(m.common.id.as_str(),
                                    "MOB_JUPITER_THE_EARTH1" | "MOB_JUPITER_YUNO" | "MOB_JUPITER_DARK_DOG" |
                                    "MOB_JUPITER_BABILION" | "MOB_JUPITER_BAAL" | "MOB_JUPITER_JUPITER");
                                let wreck = m.common.id.starts_with("MOB_GOD_GHOST_UNDINE_B");
                                assert!((jupiter && (code.contains("_11_") || code.contains("_12_")))
                                    || (wreck && code.contains("_11_SET_")), "{}: {code}", m.common.id);
                                assert!(item.reference.public_drop);
                                continue;
                            }
                            assert!((1..=33).contains(&item.reference.combat.item_class));
                            assert_eq!(item.reference.combat.set_id, 0);
                            assert!(!code.contains("_SET_"));
                            let seal = matches!(item.reference.rarity, RefItemRarity::Seal);
                            degrees[usize::from(seal)].insert(item.reference.combat.degree());
                            plus.insert(item.upgrade_level());
                            if seal {
                                seals.insert(code);
                            }
                            assert!(item.reference.public_drop);
                        },
                        ItemTypeData::Gold { .. } => gold_count += 1,
                        _ => {
                            match code.as_str() {
                                "ITEM_ETC_SD_TOKEN_03" => {
                                    silver += 1;
                                    assert_eq!(item.stack_size(), 1);
                                },
                                "ITEM_ETC_SD_TOKEN_04" => {
                                    gold_coins += 1;
                                    assert_eq!(item.stack_size(), 1);
                                },
                                _ if code.starts_with("ITEM_TALISMAN_WRECK_") => {
                                    cards += 1;
                                    assert_eq!(item.stack_size(), 1);
                                },
                                _ => {},
                            }
                            assert!(!code.contains("MALL_SPECIAL_AWAKEN"));
                            other.insert(code);
                        },
                    }
                }
                assert_eq!(roc_pieces, if id == 3877 { 3 } else { 0 });
                match id {
                    32767..=32768 => assert!((15..=25).contains(&silver) && gold_coins == 0),
                    32769..=32770 => assert!((15..=25).contains(&silver) && gold_coins == 3),
                    26681 | 26683 => assert!((30..=40).contains(&silver) && (5..=15).contains(&gold_coins)),
                    _ => assert_eq!((silver, gold_coins), (0, 0)),
                }
                assert_eq!(cards, usize::from(matches!(id,33626..=33633|33648..=33655)));
                bundles = bundles.max(gold_count);
            }
            if unique && degrees[0].is_empty() {
                no_gear += 1;
            }
            if full {
                eprintln!(
                    "{id} {} {} {:?} plan={} gear={degrees:?} plus={plus:?} gold={bundles} seals={}",
                    m.common.id,
                    m.level,
                    rarity.kind(),
                    tables.has_plan(id),
                    seals.len()
                );
                if verbose {
                    eprintln!("{id} extras {other:?}");
                    eprintln!("{id} sealed {seals:?}");
                }
            }
            if named
                && m.level <= 140
                && !matches!(id, 32816 | 32817)
                && (!tables.has_plan(id) || degrees.iter().any(BTreeSet::is_empty))
            {
                missing.push(id);
            }
        }
    }
    eprintln!("Unique templates={total} no plan={no_plan} no normal gear observed={no_gear}, named={checked}");
    assert_eq!(checked, 35);
    assert!(missing.is_empty(), "missing general or Seal gear: {missing:?}");

    // Optional unforced production rolls. Keep rates out of the assertions:
    // these counts are diagnostic and rare outcomes vary between runs.
    let Some(samples) = std::env::var_os("SILKROAD_AUDIT_KILLS") else {
        return;
    };
    let samples: u32 = samples.to_str().unwrap().parse().unwrap();
    for id in [1954, 14839, 3877, 32767, 26683, 33655, 42389] {
        let m = monsters.iter().find(|m| m.common.ref_id == id).unwrap();
        let mut gear = 0;
        let mut above_eleven = 0;
        let mut variance = 0;
        let mut blues = 0;
        let mut example = None;
        for _ in 0..samples {
            for item in tables.generate(id, m.rarity) {
                if !matches!(item.type_data, ItemTypeData::Equipment { .. }) {
                    continue;
                }
                gear += 1;
                variance += usize::from(item.variance.is_some());
                blues += usize::from(!item.magic_options().is_empty());
                if item.reference.combat.degree() > 11 {
                    above_eleven += 1;
                    example.get_or_insert(&item.reference.common.id);
                }
            }
        }
        assert_eq!(above_eleven, 0);
        eprintln!("Natural {id} kills={samples} gear={gear} D12+={above_eleven} variance={variance} blues={blues} example={example:?}");
    }
}
