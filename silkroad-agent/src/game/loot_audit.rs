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
                let boxed = m.common.id.contains("TREASUREBOX") || m.common.id.ends_with("_DROP");
                if unique && !boxed && tables.has_plan(id) && matches!(rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2) {
                    let elixirs = |items: &[Item]| {
                        items.iter().filter(|i| i.reference.common.id.starts_with("ITEM_ETC_ARCHEMY_REINFORCE_RECIPE_")).count()
                    };
                    let gold = |items: &[Item]| {
                        items.iter().filter(|i| matches!(i.type_data, ItemTypeData::Gold { .. })).count()
                    };
                    let gear = drops.iter().filter(|i| matches!(i.type_data, ItemTypeData::Equipment { .. })).count();
                    assert_eq!(elixirs(&drops), 10, "{}", m.common.id);
                    assert!(gear >= 10, "{}", m.common.id);
                    // levelgold.txt has no amounts for the highest monsters.
                    assert!(matches!(gold(&drops), 0 | 15), "{}", m.common.id);
                    assert!(m.level > 140 || gold(&drops) == 15, "{} {}", m.common.id, m.level);
                    let summoned = tables.0.generate_for(id, rarity, Kill { summoned: true, region: None }, &mut probe);
                    assert!(elixirs(&summoned) != 10 && gold(&summoned) != 15, "{}", m.common.id);
                }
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
                    32752..=32766 => assert_eq!((silver, gold_coins), (if (id - 32752) % 3 == 0 { 1 } else { 2 }, 0)),
                    32767..=32768 => assert_eq!((silver, gold_coins), (5, 0)),
                    32769..=32770 => assert_eq!((silver, gold_coins), (0, 3)),
                    26681 => assert_eq!((silver, gold_coins), (0, 4)),
                    26683 => assert_eq!((silver, gold_coins), (0, 6)),
                    _ if matches!(m.common.id.as_str(),
                        "MOB_BOSS_DUNGEON_CH_TIGERWOMAN" | "MOB_BOSS_DUNGEON_EU_KERBEROS" |
                        "MOB_BOSS_DUNGEON_AM_IVY" | "MOB_BOSS_DUNGEON_OA_URUCHI" |
                        "MOB_BOSS_DUNGEON_KK_ISYUTARU") => {
                        assert_eq!(silver, 0);
                        assert!(gold_coins <= 1);
                    },
                    _ => assert_eq!((silver, gold_coins), (0, 0)),
                }
                let expected_cards = match id {
                    33626..=33633 | 33648..=33655 => usize::from(m.common.id.as_bytes().last().unwrap() - b'0'),
                    _ => 0,
                };
                assert_eq!(cards, expected_cards, "{}", m.common.id);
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
            for item in tables.generate(id, m.rarity, Kill::default()) {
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

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_fields_only_drop_the_equipment_of_their_people() {
    use crate::world::monster_data::{is_town, region_areas, region_table};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    let monsters = Box::leak(Box::new(silkroad_data::characterdata::load_character_map(&media).unwrap()));
    let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
    let mut tables =
        LootTables::load_and_compile(&dir, 1.0, crate::world::packed_test_items(), monsters, gold).unwrap();
    let table = region_table(&media).unwrap();
    assert_eq!(tables.bind_areas(region_areas(&table)), Vec::<String>::new());
    let mut rng = StdRng::seed_from_u64(1696);
    // Jangan, Donwhang, Constantinople, Samarkand and its field 25969. Then the Donwhang Stone Cave, Hotan and a tomb level.
    let towns = [(25000, "_CH_"), (26265, "_CH_"), (26959, "_EU_"), (27244, "_EU_"), (25969, "_EU_")];
    let both = [0x8001, 23687, 0x8002];
    for (region, _) in towns.iter().filter(|(region, _)| *region != 25969) {
        assert!(is_town(silkroad_definitions::Region::new(*region)), "{region}");
    }
    // None of these has named equipment, which ignores the area. Ten pieces per kill show it soon. The levels cover every equipment class.
    for id in [1954, 5871, 14778, 1982, 2002, 3810, 3875, 22122] {
        let rarity = monsters.find_id(id).unwrap().rarity;
        let mut codes = |region: u16| {
            let mut found: Vec<&str> = Vec::new();
            for _ in 0..100 {
                let kill = Kill { summoned: false, region: Some(region) };
                for item in tables.generate_for(id, rarity, kill, &mut Natural(&mut rng)) {
                    if matches!(item.type_data, ItemTypeData::Equipment { .. })
                        && item.reference.combat.item_class <= 33
                    {
                        found.push(&item.reference.common.id);
                    }
                }
            }
            assert!(found.len() >= 1000, "{id} in {region}: {}", found.len());
            found
        };
        for (region, people) in towns {
            let codes = codes(region);
            assert!(codes.iter().all(|code| code.contains(people)), "{id} in {region}: {codes:?}");
        }
        for region in both {
            let codes = codes(region);
            assert!(["_CH_", "_EU_"].iter().all(|people| codes.iter().any(|code| code.contains(people))));
        }
    }
}

// These rare paths cannot be verified by waiting for a natural drop.
#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_supplementary_drops_keep_unallocated_probability() {
    struct Select(f64, bool);
    impl silkroad_loot::LootRandom for Select {
        fn below(&mut self, _: u64) -> u64 { 0 }
        fn probability(&mut self, chance: f64) -> bool { chance == self.0 }
        fn range(&mut self, min: u32, max: u32) -> u32 { if self.1 { max } else { min } }
    }
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    ).unwrap();
    let monsters = Box::leak(Box::new(silkroad_data::characterdata::load_character_map(&media).unwrap()));
    let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
    let tables = LootTables::load_and_compile(&dir, 0.0, crate::world::packed_test_items(), monsters, gold).unwrap();
    let hunter = monsters.find_code("MOB_TK_BONEHUNTER").unwrap();
    for (chance, expected) in [(0.0, 0), (0.000005, 0), (0.00000001, 0), (4.45e-11, 1), (1.5e-14, 1)] {
        let drops = tables.generate(hunter.common.ref_id, hunter.rarity, &mut Select(chance, true));
        let gear = drops.iter().filter(|i| matches!(i.type_data, ItemTypeData::Equipment { .. })).collect::<Vec<_>>();
        assert_eq!(gear.len(), expected);
        for item in gear {
            assert_eq!(item.reference.combat.degree(), 9);
            assert!(item.reference.public_drop && matches!(item.reference.rarity, RefItemRarity::Seal));
        }
    }
    let boss = monsters.find_code("MOB_BOSS_DUNGEON_CH_TIGERWOMAN").unwrap();
    for (chance, high, expected) in [(0.0, true, 0), (0.1, false, 0), (0.1, true, 1)] {
        let drops = tables.generate(boss.common.ref_id, boss.rarity, &mut Select(chance, high));
        assert_eq!(drops.iter().filter(|i| i.reference.common.id == "ITEM_ETC_SD_TOKEN_04").count(), expected);
    }
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_character_draws_and_unique_timer_bands() {
    struct Pick(u64, bool);
    impl silkroad_loot::LootRandom for Pick {
        fn below(&mut self, bound: u64) -> u64 { self.0 % bound }
        fn probability(&mut self, _: f64) -> bool { false }
        fn range(&mut self, min: u32, max: u32) -> u32 { if self.1 { max } else { min } }
    }
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    ).unwrap();
    let monsters = Box::leak(Box::new(silkroad_data::characterdata::load_character_map(&media).unwrap()));
    let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
    let tables = LootTables::load_and_compile(&dir, 0.0, crate::world::packed_test_items(), monsters, gold).unwrap();
    let draw = |code, roll, high| {
        let id = monsters.find_code(code).unwrap().common.ref_id;
        tables.character_rewards(id, &mut Pick(roll, high))
    };
    assert_eq!(draw("MOB_CH_TIGERWOMAN", 813, true), ["ITEM_EVENT_GACHA_CARD"]);
    assert_eq!(draw("MOB_RM_TAHOMET", 814, true), ["ITEM_EVENT_GACHA_CARD_PRE"; 3]);
    assert!(draw("MOB_TK_BONELORD", 1328, true).is_empty());
    assert_eq!(draw("MOB_TQ_WHITESNAKE", 140, true), ["ITEM_EVENT_GLOBAL_CHATTING"; 2]);
    assert_eq!(draw("MOB_TQ_WHITESNAKE", 419, false), ["ITEM_EVENT_ARCHEMY_REINFORCE_RATIO_100"]);
    assert!(draw("MOB_TQ_WHITESNAKE", 420, true).is_empty());
    assert_eq!(draw("MOB_BOSS_DUNGEON_AM_IVY", 499, true).len(), 2);
    assert!(draw("MOB_BOSS_DUNGEON_AM_IVY", 500, true).is_empty());
    assert!(draw("MOB_BOSS_DUNGEON_AM_IVY", 0, false).is_empty());

    let boss = monsters.find_code("MOB_CH_TIGERWOMAN").unwrap();
    let counts = |seconds, summoned| {
        let items = tables.generate_with_respawn(boss.common.ref_id, boss.rarity,
            Kill { summoned, region: None }, seconds, &mut Pick(0, false));
        assert!(items.len() <= 128);
        assert!(!items.iter().any(|i| silkroad_loot::CHARACTER_ITEMS.contains(&i.reference.common.id.as_str())));
        let gear = items.iter().filter(|i| matches!(i.type_data, ItemTypeData::Equipment { .. })).count();
        let seals = items.iter().filter(|i| matches!(i.reference.rarity, RefItemRarity::Seal)).count();
        let elixirs = items.iter().filter(|i| i.reference.common.id.contains("REINFORCE_RECIPE")).count();
        let heaps = items.iter().filter(|i| matches!(i.type_data, ItemTypeData::Gold { .. })).count();
        (gear, seals, elixirs, heaps)
    };
    // No optional chances succeed. Guaranteed bonus Seals still appear.
    for (minutes, expected) in [
        (0, (10, 0, 10, 15)), (89, (10, 0, 10, 15)), (90, (12, 0, 12, 15)),
        (180, (13, 0, 13, 17)), (270, (15, 0, 15, 18)), (360, (16, 0, 16, 20)),
        (720, (19, 1, 18, 20)), (1440, (22, 2, 20, 21)),
    ] {
        assert_eq!(counts(minutes * 60, false), expected, "{minutes} minutes");
    }
    assert_eq!(counts(86400, true), (0, 0, 0, 0));
}

struct Natural<'a>(&'a mut StdRng);
impl silkroad_loot::LootRandom for Natural<'_> {
    fn below(&mut self, bound: u64) -> u64 {
        self.0.random_range(0..bound)
    }
    fn probability(&mut self, p: f64) -> bool {
        self.0.random_bool(p.clamp(0.0, 1.0))
    }
    fn range(&mut self, min: u32, max: u32) -> u32 {
        self.0.random_range(min..=max)
    }
}

/// One record per active Media monster, including those with no execution plan.
/// Structural inspection avoids hiding rare table entries behind sampling error.
#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2. Optional SILKROAD_DROP_REPORT is a local JSONL file"]
fn all_monster_coverage() {
    use std::io::Write;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    ).unwrap();
    let monsters = Box::leak(Box::new(silkroad_data::characterdata::load_character_map(&media).unwrap()));
    let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
    let tables = LootTables::load_and_compile(&dir, 1.0, crate::world::packed_test_items(), monsters, gold).unwrap();
    let mut file = std::env::var_os("SILKROAD_DROP_REPORT")
        .map(|p| std::io::BufWriter::new(std::fs::File::create_new(p).unwrap()));
    let mut total = 0;
    let mut plans = 0;
    let mut uniques = 0;
    let mut covered = [0; 3];
    for m in monsters.iter().filter(|m| m.common.service && m.common.id.starts_with("MOB_")) {
        total += 1;
        let unique = matches!(m.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2);
        uniques += usize::from(unique);
        let plan = tables.coverage(m.common.ref_id, unique);
        if let Some(c) = &plan {
            plans += 1;
            covered[0] += i32::from(c.gold.is_some());
            covered[1] += i32::from(c.equipment || !c.assigned_gear.is_empty());
            covered[2] += i32::from(!c.consumables.is_empty());
        }
        if let Some(f) = &mut file {
            writeln!(f, "{}", serde_json::json!({
                "id":m.common.ref_id,"monster":m.common.id,"level":m.level,
                "unique":unique,"plan":plan
            })).unwrap();
        }
    }
    if let Some(f) = &mut file { f.flush().unwrap(); }
    println!("monsters={total} plans={plans} unique={uniques} gold={} equipment={} consumable={}", covered[0], covered[1], covered[2]);
    assert!(total > 0 && plans > 0 && uniques > 0);
    assert!(covered.iter().all(|n| *n > 0 && *n <= plans));
}
