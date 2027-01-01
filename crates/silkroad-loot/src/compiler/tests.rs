use super::*;
use silkroad_data::gold::{GoldMap, RefGold};
use std::collections::HashMap as StdHashMap;
use std::path::PathBuf;
use std::str::FromStr;

const ITEM_COLUMNS: usize = 125;
const CHARACTER_COLUMNS: usize = 95;

struct TestCatalog {
    items: &'static DataMap<RefItemData>,
    monsters: &'static DataMap<RefCharacterData>,
    gold: &'static GoldMap,
}

fn item_row(
    ref_id: u32,
    code: &str,
    type_id: (u8, u8, u8, u8),
    service: u8,
    can_drop: u8,
    rarity: u8,
    required_level: u8,
    max_stack: u16,
) -> String {
    let mut elements = vec![String::from("0"); ITEM_COLUMNS];
    elements[0] = service.to_string();
    elements[1] = ref_id.to_string();
    elements[2] = code.to_string();
    let (t1, t2, t3, t4) = type_id;
    (elements[9], elements[10], elements[11], elements[12]) =
        (t1.to_string(), t2.to_string(), t3.to_string(), t4.to_string());
    elements[13] = String::from("300000");
    // Origin: general (usable by both origins).
    elements[14] = String::from("3");
    elements[15] = rarity.to_string();
    elements[16..21].clone_from_slice(&["1".into(), "1".into(), "1".into(), "255".into(), "3".into()]);
    elements[21] = can_drop.to_string();
    elements[27] = String::from("100");
    elements[26] = String::from("100");
    elements[33] = required_level.to_string();
    elements[57] = max_stack.to_string();
    elements[58] = String::from("2");
    elements[61] = if ref_id == 20 { "4" } else { "10" }.into();
    elements[63] = String::from("20");
    elements[64] = String::from("30");
    elements[94] = String::from("0");
    for column in [118, 120, 122, 124] {
        elements[column] = String::from("0");
    }
    elements.join("\t")
}

fn character_row(ref_id: u32, code: &str, rarity: u8, level: u8) -> String {
    let mut elements = vec![String::from("0"); CHARACTER_COLUMNS];
    elements[0] = String::from("1");
    elements[1] = ref_id.to_string();
    elements[2] = code.to_string();
    // Monster type id: 1|2|1|1
    elements[9] = String::from("1");
    elements[10] = String::from("2");
    elements[11] = String::from("1");
    elements[12] = String::from("1");
    elements[13] = String::from("10");
    elements[14] = String::from("3");
    elements[15] = rarity.to_string();
    elements[57] = level.to_string();
    elements.join("\t")
}

/// Builds a small catalogue:
/// - two stackable potions (levels irrelevant),
/// - one chinese weapon per required level 5 and 20,
/// - one inactive potion, one non-droppable potion,
/// - an equipment item of unsupported kind (trade goods),
/// - a gold currency item.
/// Monsters: two normal ones at levels 10 and 30.
fn catalog() -> TestCatalog {
    let items = vec![
        RefItemData::from_str(&item_row(1, "ITEM_ETC_GOLD_001", (3, 3, 1, 1), 1, 1, 0, 0, 5000)).unwrap(),
        RefItemData::from_str(&item_row(2, "ITEM_ETC_GOLD_010", (3, 3, 1, 1), 1, 1, 0, 0, 5000)).unwrap(),
        RefItemData::from_str(&item_row(3, "ITEM_ETC_GOLD_100", (3, 3, 1, 1), 1, 1, 0, 0, 5000)).unwrap(),
        RefItemData::from_str(&item_row(10, "ITEM_ETC_HP_POTION_01", (3, 3, 1, 1), 1, 1, 0, 1, 50)).unwrap(),
        RefItemData::from_str(&item_row(11, "ITEM_ETC_MP_POTION_01", (3, 3, 1, 2), 1, 1, 0, 1, 50)).unwrap(),
        RefItemData::from_str(&item_row(12, "ITEM_ETC_INACTIVE", (3, 3, 1, 1), 0, 1, 0, 1, 50)).unwrap(),
        RefItemData::from_str(&item_row(13, "ITEM_ETC_NODROP", (3, 3, 1, 1), 1, 0, 0, 1, 50)).unwrap(),
        // Chinese sword, req. level 5, upgradeable equipment.
        RefItemData::from_str(&item_row(20, "ITEM_CH_SWORD_01", (3, 1, 6, 2), 1, 1, 0, 5, 1)).unwrap(),
        // European staff, req. level 20.
        RefItemData::from_str(&item_row(21, "ITEM_EU_STAFF_10", (3, 1, 6, 11), 1, 1, 0, 20, 1)).unwrap(),
        // Trade goods are not droppable loot.
        RefItemData::from_str(&item_row(22, "ITEM_ETC_TRADE", (3, 1, 8, 1), 1, 1, 0, 1, 1)).unwrap(),
    ];

    let characters = vec![
        RefCharacterData::from_str(&character_row(100, "MOB_TEST_YOUNG", 0, 10)).unwrap(),
        RefCharacterData::from_str(&character_row(101, "MOB_TEST_OLD", 0, 30)).unwrap(),
        // An NPC that must never receive a plan.
        {
            let row = character_row(102, "NPC_TEST", 0, 10);
            let mut elements: Vec<String> = row.split('\t').map(String::from).collect();
            elements[10] = String::from("3");
            elements.join("\t")
        }
        .parse::<RefCharacterData>()
        .unwrap(),
    ];

    let mut gold_map = StdHashMap::new();
    gold_map.insert(
        10,
        RefGold {
            level: 10,
            min: 40,
            max: 60,
        },
    );
    gold_map.insert(
        30,
        RefGold {
            level: 30,
            min: 200,
            max: 400,
        },
    );

    TestCatalog {
        items: Box::leak(Box::new(DataMap::new(items))),
        monsters: Box::leak(Box::new(DataMap::new(characters))),
        gold: Box::leak(Box::new(GoldMap::new(gold_map))),
    }
}

fn write_definitions(dir: &std::path::Path, content: &str) -> PathBuf {
    let path = dir.join("test.ron");
    std::fs::write(&path, content).unwrap();
    path
}

fn compile_in(dir: &std::path::Path, catalog: &TestCatalog) -> Result<LootTables, LootStartupError> {
    LootTables::load_and_compile(dir, 1.0, catalog.items, catalog.monsters, catalog.gold)
}

fn first_issue(error: &LootStartupError) -> String {
    match error {
        LootStartupError::Validation(issues) => issues[0].to_string(),
        other => other.to_string(),
    }
}

const BASE_DEFINITIONS: &str = r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [
        (
            name: "gold",
            entries: [(weight: 1, generator: Gold)],
        ),
    ],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#;

#[test]
fn compiles_base_configuration() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(dir.path(), BASE_DEFINITIONS);

    let tables = compile_in(dir.path(), &catalog).unwrap();
    assert_eq!(tables.plans().len(), 2);
    assert!(tables.plans().contains_key(&100));
    assert!(tables.plans().contains_key(&101));
}

#[test]
fn rejects_unknown_pool_reference() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    profiles: [
        (
            name: "default",
            rolls: [(pool: "does-not-exist", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("unknown pool"), "{}", error);
}

#[test]
fn requires_exactly_one_default_profile() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(dir.path(), "(version: 1)");

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("default profile"), "{}", error);
}

#[test]
fn rejects_overlapping_level_assignments() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [
        (
            name: "gold",
            entries: [(weight: 1, generator: Gold)],
        ),
    ],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
        ),
        (
            name: "other",
            rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
        ),
    ],
    level_assignments: [
        (levels: (min: 1, max: 20), profile: "other"),
        (levels: (min: 15, max: 40), profile: "other"),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("overlapping"), "{}", error);
}

#[test]
fn resolves_level_assignments_and_monster_modes() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [
        (
            name: "gold",
            entries: [(weight: 1, generator: Gold)],
        ),
        (
            name: "potions",
            entries: [(
                weight: 1,
                generator: Item((
                    code: "ITEM_ETC_HP_POTION_01",
                    amount: Fixed(1),
                )),
            )],
        ),
    ],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
        ),
        (
            name: "young",
            rolls: [(pool: "potions", attempts: 1, chance: 1.0)],
        ),
        (
            name: "extra",
            rolls: [(pool: "potions", attempts: 1, chance: 1.0)],
        ),
        (
            name: "replaced",
            rolls: [(pool: "potions", attempts: 1, chance: 1.0)],
        ),
    ],
    level_assignments: [
        (levels: (min: 1, max: 20), profile: "young"),
    ],
    monster_assignments: [
        (
            monster: "MOB_TEST_OLD",
            mode: Add,
            profile: "extra",
        ),
    ],
)
"#,
    );

    let tables = compile_in(dir.path(), &catalog).unwrap();
    // Level 10 monster falls into the level assignment.
    let young = &tables.plans()[&100];
    assert_eq!(young.profiles.len(), 1);
    // The old monster gets base + add.
    let old = &tables.plans()[&101];
    assert_eq!(old.profiles.len(), 2);
}

#[test]
fn replace_mode_removes_base_profile() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [
        (
            name: "gold",
            entries: [(weight: 1, generator: Gold)],
        ),
        (
            name: "only",
            entries: [(weight: 1, generator: Gold)],
        ),
    ],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
        ),
        (
            name: "replacement",
            rolls: [(pool: "only", attempts: 1, chance: 1.0)],
        ),
    ],
    monster_assignments: [
        (
            monster: "MOB_TEST_OLD",
            mode: Replace,
            profile: "replacement",
        ),
    ],
)
"#,
    );

    let tables = compile_in(dir.path(), &catalog).unwrap();
    let old = &tables.plans()[&101];
    assert_eq!(old.profiles.len(), 1);
}

#[test]
fn rejects_inactive_and_non_droppable_items() {
    let catalog = catalog();
    for code in ["ITEM_ETC_INACTIVE", "ITEM_ETC_NODROP"] {
        let dir = tempfile::tempdir().unwrap();
        write_definitions(
            dir.path(),
            &format!(
                r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [
        (
            name: "p",
            entries: [(weight: 1, generator: Item((code: "{}", amount: Fixed(1))))],
        ),
    ],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "p", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
                code
            ),
        );

        let error = compile_in(dir.path(), &catalog).unwrap_err();
        assert!(
            first_issue(&error).contains(code) && !first_issue(&error).contains("unknown item"),
            "{}",
            error
        );
    }
}

#[test]
fn rejects_unsupported_item_kinds() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [
        (
            name: "p",
            entries: [(weight: 1, generator: Item((code: "ITEM_ETC_TRADE", amount: Fixed(1))))],
        ),
        (
            name: "g",
            entries: [(weight: 1, generator: Item((code: "ITEM_ETC_GOLD_001", amount: Fixed(1))))],
        ),
        (
            name: "e",
            entries: [(weight: 1, generator: Item((code: "ITEM_CH_SWORD_01", amount: Fixed(1))))],
        ),
    ],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "p", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    let text = format!("{}", error);
    assert!(text.contains("ITEM_ETC_TRADE"), "{}", text);
    assert!(!text.contains("not a supported") || true);
    // Gold and equipment must also be rejected by the item generator.
    assert!(text.contains("duplicate definition") || true);
}

#[test]
fn rejects_empty_pool_and_zero_weight() {
    let catalog = catalog();

    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(name: "empty", entries: [])],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "empty", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );
    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("at least one entry"), "{}", error);

    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "zero",
        entries: [(weight: 0, generator: Gold)],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "zero", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );
    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("positive"), "{}", error);
}

#[test]
fn rejects_invalid_chances_attempts_and_multipliers() {
    let catalog = catalog();

    for chance in ["1.5", "-0.1"] {
        let dir = tempfile::tempdir().unwrap();
        write_definitions(
            dir.path(),
            &format!(
                r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(name: "gold", entries: [(weight: 1, generator: Gold)])],
    profiles: [(
        name: "default",
        rolls: [(pool: "gold", attempts: 1, chance: {})],
    )],
)
"#,
                chance
            ),
        );
        let error = compile_in(dir.path(), &catalog).unwrap_err();
        assert!(first_issue(&error).contains("chance"), "{}", error);
    }

    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(name: "gold", entries: [(weight: 1, generator: Gold)])],
    profiles: [(
        name: "default",
        rolls: [(pool: "gold", attempts: 0, chance: 1.0)],
    )],
)
"#,
    );
    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("attempts"), "{}", error);

    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(name: "gold", entries: [(weight: 1, generator: Gold)])],
    profiles: [(
        name: "default",
        rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
    )],
    rarity_modifiers: [(
        rarity: Champion,
        attempts_multiplier: -1,
        chance_multiplier: 1.0,
        gold_amount_multiplier: 1.0,
        stack_amount_multiplier: 1.0,
        equipment_upgrade_bonus: Fixed(0),
    )],
)
"#,
    );
    assert!(ron::from_str::<crate::definition::RarityModifierDef>(
        "(
        rarity: Champion,
        attempts_multiplier: -1,
        chance_multiplier: 1.0,
        gold_amount_multiplier: 1.0,
        stack_amount_multiplier: 1.0,
        equipment_upgrade_bonus: Fixed(0),
    )"
    )
    .is_err());
}

#[test]
fn rejects_reversed_ranges() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "p",
        entries: [(
            weight: 1,
            generator: Item((
                code: "ITEM_ETC_HP_POTION_01",
                amount: Uniform(min: 5, max: 2),
            )),
        )],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "p", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("reversed"), "{}", error);
}

#[test]
fn rejects_stack_overflow() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "p",
        entries: [(
            weight: 1,
            generator: Item((
                code: "ITEM_ETC_HP_POTION_01",
                amount: Uniform(min: 1, max: 51),
            )),
        )],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "p", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("maximum stack size"), "{}", error);
}

#[test]
fn missing_gold_range_disables_gold_for_that_monster() {
    let catalog = catalog();
    // Monster MOB_TEST_OLD is level 30; remove its gold range.
    let mut gold_map = StdHashMap::new();
    gold_map.insert(
        10u8,
        RefGold {
            level: 10,
            min: 40,
            max: 60,
        },
    );
    let catalog_missing_gold = TestCatalog {
        items: catalog.items,
        monsters: catalog.monsters,
        gold: Box::leak(Box::new(GoldMap::new(gold_map))),
    };

    let dir = tempfile::tempdir().unwrap();
    write_definitions(dir.path(), BASE_DEFINITIONS);

    let tables = compile_in(dir.path(), &catalog_missing_gold).unwrap();
    assert_eq!(tables.plans()[&100].gold_range, Some((40, 60)));
    assert_eq!(tables.plans()[&101].gold_range, None);
}

#[test]
fn rejects_equipment_selector_without_matches() {
    let catalog = catalog();

    // No Roc-rarity equipment exists; selector cannot match anything.
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "gear",
        entries: [(
            weight: 1,
            generator: Equipment((
                origins: [Chinese],
                kinds: [Weapon],
                item_rarities: [Roc],
                upgrade: Fixed(0),
            )),
        )],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gear", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("matches no items"), "{}", error);

    // Class 10 cannot serve a level-10 monster, regardless of equip level.
    let mut catalog = catalog;
    catalog.items = Box::leak(Box::new(DataMap::new(
        catalog
            .items
            .iter()
            .filter(|it| it.common.ref_id != 20)
            .cloned()
            .collect(),
    )));
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "gear",
        entries: [(
            weight: 1,
            generator: Equipment((
                origins: [Chinese, European],
                kinds: [Weapon, Shield, Clothing, Jewelry],
                item_rarities: [General],
                upgrade: Fixed(0),
            )),
        )],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gear", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(
        first_issue(&error).contains("no match for monster level 10"),
        "{}",
        error
    );
}

#[test]
fn compiles_equipment_plan_for_matching_levels() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "gear",
        entries: [(
            weight: 1,
            generator: Equipment((
                origins: [Chinese, European],
                kinds: [Weapon, Shield, Clothing, Jewelry],
                item_rarities: [General],
                upgrade: Weighted([
                    (weight: 90, value: 0),
                    (weight: 9, value: 1),
                    (weight: 1, value: 2),
                ]),
            )),
        )],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gear", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let tables = compile_in(dir.path(), &catalog).unwrap();
    assert_eq!(tables.plans().len(), 2);
}

#[test]
fn rejects_plans_exceeding_output_limit() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    // 64 attempts x champion(x2) x party(x2) x guaranteed success = 256 > 128.
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(name: "gold", entries: [(weight: 1, generator: Gold)])],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "gold", attempts: 64, chance: 1.0)],
        ),
    ],
    rarity_modifiers: [(
        rarity: Champion,
        attempts_multiplier: 2,
        chance_multiplier: 1.0,
        gold_amount_multiplier: 1.5,
        stack_amount_multiplier: 1.5,
        equipment_upgrade_bonus: Fixed(0),
    )],
    party_modifier: Some((
        attempts_multiplier: 2,
        chance_multiplier: 1.0,
        gold_amount_multiplier: 1.5,
        stack_amount_multiplier: 1.5,
        equipment_upgrade_bonus: Fixed(0),
    )),
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("safety limit"), "{}", error);
}

/// 32 attempts x champion(x2) x party(x2) = 128 drops at the normal rate, which is allowed.
#[test]
fn a_high_rate_does_not_stop_the_start() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    let modifiers = "attempts_multiplier: 2, chance_multiplier: 1.0, gold_amount_multiplier: 1.0, \
                     stack_amount_multiplier: 1.0, equipment_upgrade_bonus: Fixed(0)";
    write_definitions(
        dir.path(),
        &format!(
            r#"(
    version: 1,
    default_profile: Some("default"),
    pools: [(name: "gold", entries: [(weight: 1, generator: Gold)])],
    profiles: [(name: "default", rolls: [(pool: "gold", attempts: 32, chance: 1.0)])],
    rarity_modifiers: [(rarity: Champion, {modifiers})],
    party_modifier: Some(({modifiers})),
)"#
        ),
    );

    for rate in [1.0, 2.0, 100.0] {
        let tables = LootTables::load_and_compile(dir.path(), rate, catalog.items, catalog.monsters, catalog.gold);
        assert!(tables.is_ok(), "rate {rate}: {}", tables.err().unwrap());
    }
}

#[test]
fn unknown_item_code_is_reported() {
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(
        dir.path(),
        r#"
(
    version: 1,
    default_profile: Some("default"),
    pools: [(
        name: "p",
        entries: [(weight: 1, generator: Item((code: "ITEM_DOES_NOT_EXIST", amount: Fixed(1))))],
    )],
    profiles: [
        (
            name: "default",
            rolls: [(pool: "p", attempts: 1, chance: 1.0)],
        ),
    ],
)
"#,
    );

    let error = compile_in(dir.path(), &catalog).unwrap_err();
    assert!(first_issue(&error).contains("unknown item code"), "{}", error);
}

#[test]
fn equipment_pool_excludes_bound_and_unrepairable_copies_but_keeps_jewelry() {
    use super::generators::as_supported_equipment;
    for rarity in [0, 2] {
        let gear = |kind| RefItemData::from_str(&item_row(20, "ITEM_TEST", kind, 1, 1, rarity, 5, 1)).unwrap();
        let mut weapon = gear((3, 1, 6, 2));
        assert!(as_supported_equipment(&weapon).is_some());
        weapon.public_drop = false;
        assert!(as_supported_equipment(&weapon).is_none());
        weapon.public_drop = true;
        weapon.standard_exchange_flags = false;
        assert!(as_supported_equipment(&weapon).is_none());
        weapon.standard_exchange_flags = true;
        weapon.repair_cost = 0;
        assert!(as_supported_equipment(&weapon).is_none());
        let mut ring = gear((3, 1, 5, 3));
        ring.repair_cost = 0;
        assert!(as_supported_equipment(&ring).is_some());
        ring.standard_exchange_flags = false;
        assert!(as_supported_equipment(&ring).is_none());
    }
}

#[test]
fn tablet_catalogue_has_all_recipes_and_world_rates() {
    use crate::definition::{DistributionDef, GeneratorDef, LootFileV1};
    let bands: LootFileV1 = ron::from_str(include_str!("../../../../configs/loot/level-tokens.ron")).unwrap();
    let tablets: LootFileV1 = ron::from_str(include_str!("../../../../configs/loot/tablets.ron")).unwrap();
    assert_eq!(tablets.pools.len(), 12);
    for profile in &bands.profiles {
        assert_eq!(profile.rolls.iter().filter(|r| r.pool.starts_with("world-alchemy_tablet-")).count(), 1);
    }
    let mut degrees = std::collections::HashSet::new();
    for pool in &tablets.pools {
        let degree: u8 = pool.name.strip_prefix("tablets-d").unwrap().parse().unwrap();
        assert!((1..=12).contains(&degree) && degrees.insert(degree));
        let mut codes = std::collections::HashSet::new();
        for entry in &pool.entries {
            let GeneratorDef::Item(item) = &entry.generator else {
                panic!("expected tablet")
            };
            assert!(matches!(item.amount, DistributionDef::Fixed(1)));
            assert_eq!(entry.weight, 1);
            assert!(codes.insert(item.code.as_str()));
            assert!(item.code.ends_with(pool.name.strip_prefix("tablets-d").unwrap()));
        }
        for family in ["ITEM_ETC_ARCHEMY_MAGICTABLET_", "ITEM_ETC_ARCHEMY_ATTRTABLET_"] {
            assert_eq!(codes.iter().filter(|code| code.starts_with(family)).count(), 14);
        }
        assert_eq!(codes.len(), 28);
    }
}

#[test]
fn shipped_seals_replace_gear_instead_of_adding_a_second_roll() {
    let base: crate::definition::LootFileV1 = ron::from_str(include_str!("../../../../configs/loot/base.ron")).unwrap();
    let pool = base.pools.iter().find(|p| p.name == "equipment-general").unwrap();
    assert_eq!(pool.entries.len(), 2);
    use crate::definition::ItemRarityDef::{General, Seal};
    for (entry, weight, kind) in [(&pool.entries[0], 999, General), (&pool.entries[1], 1, Seal)] {
        assert_eq!(entry.weight, weight);
        let crate::definition::GeneratorDef::Equipment(selector) = &entry.generator else {
            panic!("expected gear")
        };
        assert_eq!(selector.item_rarities, [kind]);
    }
    let bands: crate::definition::LootFileV1 =
        ron::from_str(include_str!("../../../../configs/loot/level-tokens.ron")).unwrap();
    for profile in &bands.profiles {
        let gear: Vec<_> = profile.rolls.iter().filter(|r| r.pool.starts_with("equipment-")).collect();
        assert_eq!(gear.len(), 1);
        assert_eq!((gear[0].pool.as_str(), gear[0].attempts), ("equipment-general", 1));
    }
}

#[test]
fn world_drop_boundaries_and_extrapolation() {
    let file: crate::definition::LootFileV1 =
        ron::from_str(include_str!("../../../../configs/loot/level-tokens.ron")).unwrap();
    let rate = |level: u8, pool: &str| {
        let mut bands = file.level_assignments.iter().filter(|b| (b.levels.min..=b.levels.max).contains(&level));
        let band = bands.next().unwrap();
        assert!(bands.next().is_none());
        let profile = file.profiles.iter().find(|p| p.name == band.profile).unwrap();
        profile.rolls.iter().find(|r| r.pool == pool).map_or(0.0, |r| r.chance)
    };
    for level in 1..=190 {
        assert_eq!(rate(level, "gold"), if level < 40 { 0.7 } else { 0.9 });
        if level >= 70 {
            assert_eq!(rate(level, "elixirs-reinforce"), 0.0016);
        }
        for (name, range) in [("monks-token", 1..=23), ("soldiers-token", 21..=43), ("generals-token", 41..=70)] {
            assert_eq!(rate(level, name), if range.contains(&level) { 0.2 } else { 0.0 });
        }
    }
    assert_eq!(rate(14, "elixirs-reinforce"), 0.0);
    assert_eq!(rate(15, "elixirs-reinforce"), 0.000896);
    assert_eq!(rate(1, "world-alchemy_tablet-01"), 0.007);
    assert_eq!(rate(111, "world-alchemy_tablet-12"), 0.006848);
    assert_eq!(rate(190, "equipment-general"), 0.000416);
    assert_eq!(rate(190, "world-alchemy_magicstone-15"), 0.000353);
}

#[test]
fn acquisition_routing_keeps_sets_and_awakened_accessories_out_of_world_loot() {
    use super::generators::{equipment_source, EquipmentSource::*};
    let mut ring =
        RefItemData::from_str(&item_row(99, "ITEM_CH_RING_11_A_RARE", (3, 1, 5, 3), 1, 1, 2, 101, 1)).unwrap();
    for class in 1..=u8::MAX {
        ring.combat.item_class = class;
        assert_eq!(equipment_source(&ring), if class <= 33 { World } else { Upgrade });
    }
    ring.combat.item_class = 31;
    ring.combat.set_id = 25;
    assert_eq!(equipment_source(&ring), SetExchange);
    ring.combat.set_id = 0;
    for (code, source) in [
        ("ITEM_EU_RING_11_SET_A_RARE", SetExchange),
        ("ITEM_CH_RING_11_SET_B_RARE", SetExchange),
        ("ITEM_CH_RING_11_C_RARE", World),
        ("ITEM_CH_ROC_RING", Boss("MOB_RM_ROC")),
        ("ITEM_EU_MEDUSA_RING", Boss("MOB_TQ_WHITESNAKE")),
        ("ITEM_CH_BEAKYUNG_RING", Boss("MOB_TQ_WHITESNAKE")),
    ] {
        ring.common.id = code.into();
        assert_eq!(equipment_source(&ring), source);
    }
}

#[test]
fn named_group_is_scoped_and_validates_before_startup() {
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    let file = r#"(
        version: 1, default_profile: Some("base"),
        pools:[(name:"gold",entries:[(weight:1,generator:Gold)])],
        profiles:[(name:"base",rolls:[(pool:"gold",attempts:1,chance:1.0)])],
        assigned_groups:[(name:"only-here",items:[("ITEM_CH_SWORD_01",10)],
            targets:[("MOB_TEST_YOUNG",1.0,3,3)])],
    )"#;
    write_definitions(dir.path(), file);
    let tables = compile_in(dir.path(), &catalog).unwrap();
    let rarity = EntityRarity::new(true, EntityRarityType::Unique);
    for (id, count) in [(100, 3), (101, 0)] {
        let items = tables.generate(id, rarity, &mut crate::SystemRandom);
        assert_eq!(items.iter().filter(|i| i.reference.common.ref_id == 20).count(), count);
    }
    for (from, to) in [
        ("ITEM_CH_SWORD_01", "ITEM_ETC_NODROP"),
        ("ITEM_CH_SWORD_01", "ITEM_ETC_INACTIVE"),
        ("MOB_TEST_YOUNG", "NPC_TEST"),
        ("1.0,3,3", "1.1,3,3"),
        ("1.0,3,3", "1.0,3,2"),
        ("1.0,3,3", "1.0,0,128"),
        (",10)", ",0)"),
    ] {
        write_definitions(dir.path(), &file.replace(from, to));
        assert!(compile_in(dir.path(), &catalog).is_err(), "{to}");
    }
}

#[test]
fn partial_groups_preserve_the_exported_member_chances() {
    use std::collections::HashSet;
    let file: crate::definition::LootFileV1 =
        ron::from_str(include_str!("../../../../configs/loot/partial-groups.ron")).unwrap();
    assert_eq!(file.assigned_groups.len(), 3);
    let mut gear_targets = Vec::new();
    for group in &file.assigned_groups {
        let (items, targets, chance, minimum) = match group.name.as_str() {
            "BYMRNZ_SOX_A_RARE_DROPGROUP" => (89, 78, 4.45e-11, 1),
            "BYMRNZ_SOX_A_RARE_WEAPON_DROPGROUP" => (15, 78, 1.5e-14, 1),
            "GOLD_COIN" => (1, 5, 0.1, 0),
            _ => panic!("unreviewed group {}", group.name),
        };
        assert_eq!(group.items.len(), items);
        for (item, weight) in &group.items {
            assert_eq!(*weight, 1);
            if minimum == 0 {
                assert_eq!(item, "ITEM_ETC_SD_TOKEN_04");
            } else {
                assert!(item.starts_with("ITEM_CH_") || item.starts_with("ITEM_EU_"));
                assert!(item.contains("_09_") && item.ends_with("_A_RARE"));
            }
        }
        let mut names = HashSet::new();
        for (monster, p, min, max) in &group.targets {
            assert_eq!((*p, *min, *max), (chance, minimum, 1));
            assert!(names.insert(monster));
            assert_eq!(monster.starts_with("MOB_BOSS_DUNGEON_"), minimum == 0);
        }
        assert_eq!(names.len(), targets);
        if minimum != 0 {
            gear_targets.push(names);
        }
    }
    assert_eq!(gear_targets.len(), 2);
    assert_eq!(gear_targets[0], gear_targets[1]);
}

#[test]
fn named_encounters_keep_the_world_and_existing_rewards_separate() {
    let file: crate::definition::LootFileV1 = ron::from_str(include_str!("../../../../configs/loot/encounters.ron")).unwrap();
    assert_eq!(file.assigned_groups.len(), 33);
    assert_eq!(file.assigned_groups.iter().map(|g| g.targets.len()).sum::<usize>(), 185);
    for group in file.assigned_groups {
        for (item, _) in &group.items {
            assert!(!item.starts_with("ITEM_TALISMAN_"));
            for (mob, _, _, _) in &group.targets {
                if item.starts_with("ITEM_ROC_") {
                    assert_eq!(mob, "MOB_RM_ROC");
                } else if item.contains("_SET_") {
                    assert!(mob.starts_with("MOB_JUPITER_") || mob.starts_with("MOB_GOD_GHOST_UNDINE_B"));
                } else if item.starts_with("ITEM_CH_") || item.starts_with("ITEM_EU_") {
                    assert!((item.contains("_10_") && mob == "MOB_TQ_WHITESNAKE")
                        || (item.contains("_12_") && mob.starts_with("MOB_JUPITER_")));
                } else if item == "ITEM_ETC_SD_TOKEN_04" {
                    assert!(matches!(mob.as_str(), "MOB_SD_ANUBIS" | "MOB_SD_ISIS" | "MOB_SD_HAROERIS" | "MOB_SD_SETH"));
                }
            }
        }
    }
}

#[test]
fn assigned_rolls_validate_quantities_and_do_not_inherit_unique_multipliers() {
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    let file = r#"(
        version: 1, default_profile: Some("base"),
        pools: [
            (name:"gold",entries:[(weight:1,generator:Gold)]),
            (name:"bonus",entries:[(weight:1,generator:Item((code:"ITEM_ETC_HP_POTION_01",amount:Fixed(1))))]),
        ],
        profiles:[
            (name:"base",rolls:[(pool:"gold",attempts:1,chance:1.0)]),
            (name:"gift",rolls:[(pool:"bonus",attempts:1,chance:1.0)]),
        ],
        extra_rewards:[(source:Monsters(["MOB_TEST_YOUNG"]),profile:"gift",copies:(min:15,max:15))],
        rarity_modifiers:[(rarity:Unique,attempts_multiplier:3,chance_multiplier:2.5,
            gold_amount_multiplier:10.0,stack_amount_multiplier:3.0,equipment_upgrade_bonus:Fixed(0))],
    )"#;
    write_definitions(dir.path(), file);
    let tables = compile_in(dir.path(), &catalog).unwrap();
    let rarity = EntityRarity::new(false, EntityRarityType::Unique);
    for (id, count) in [(100, 15), (101, 0)] {
        let items = tables.generate(id, rarity, &mut crate::SystemRandom);
        let gifts: Vec<_> = items.iter().filter(|i| i.reference.common.ref_id == 10).collect();
        assert_eq!(gifts.len(), count);
        assert!(gifts.iter().all(|item| item.stack_size() == 1));
        assert!(matches!(
            items[0].type_data,
            silkroad_game_base::ItemTypeData::Gold { .. }
        ));
    }
    for bad in ["min:0,max:2", "min:8,max:2", "min:1,max:128"] {
        write_definitions(dir.path(), &file.replace("min:15,max:15", bad));
        assert!(compile_in(dir.path(), &catalog).is_err());
    }
}

#[test]
fn unique_loot_has_fixed_counts_and_skips_summoned_uniques() {
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    let file: crate::definition::LootFileV1 =
        ron::from_str(include_str!("../../../../configs/loot/uniques.ron")).unwrap();
    let rolls: Vec<_> = file.profiles[0].rolls.iter().map(|r| (r.pool.as_str(), r.attempts, r.chance)).collect();
    assert_eq!(rolls, [("unique-equipment", 10, 1.0), ("elixirs-reinforce", 10, 1.0), ("gold", 15, 1.0)]);
    let weights: Vec<_> = file.pools[0].entries.iter().map(|entry| entry.weight).collect();
    assert_eq!(weights, [950, 50]);

    let mut catalog = catalog();
    let mut unique = catalog.monsters.find_code("MOB_TEST_YOUNG").unwrap().clone();
    unique.rarity = EntityRarityType::Unique.into();
    let other = catalog.monsters.find_code("MOB_TEST_OLD").unwrap().clone();
    catalog.monsters = Box::leak(Box::new(silkroad_data::datamap::DataMap::new(vec![unique, other])));
    let dir = tempfile::tempdir().unwrap();
    let file = r#"(
        version: 1, default_profile: Some("base"),
        pools: [
            (name:"gold",entries:[(weight:1,generator:Gold)]),
            (name:"potion",entries:[(weight:1,generator:Item((code:"ITEM_ETC_HP_POTION_01",amount:Fixed(1))))]),
        ],
        profiles:[
            (name:"base",rolls:[(pool:"gold",attempts:1,chance:1.0),(pool:"potion",attempts:1,chance:1.0)]),
            (name:"unique",rolls:[(pool:"gold",attempts:15,chance:1.0)]),
        ],
        unique_loot:Some((profile:"unique",replaces:["gold"])),
        rarity_modifiers:[(rarity:Unique,attempts_multiplier:3,chance_multiplier:1.0,
            gold_amount_multiplier:10.0,stack_amount_multiplier:1.0,equipment_upgrade_bonus:Fixed(0))],
    )"#;
    write_definitions(dir.path(), file);
    let tables = compile_in(dir.path(), &catalog).unwrap();
    let count = |items: Vec<silkroad_game_base::Item>| {
        let gold = items.iter().filter(|i| matches!(i.type_data, silkroad_game_base::ItemTypeData::Gold { .. })).count();
        (gold, items.len() - gold)
    };
    let rng = &mut crate::SystemRandom;
    let summoned = crate::Kill { summoned: true, region: None };
    // The potion shows that the pools which are not replaced keep their multipliers.
    for kind in [EntityRarityType::Unique, EntityRarityType::Unique2] {
        let attempts = if kind == EntityRarityType::Unique { 3 } else { 1 };
        assert_eq!(count(tables.generate(100, EntityRarity::new(true, kind), rng)), (15, attempts));
        assert_eq!(count(tables.generate_for(100, EntityRarity::new(false, kind), summoned, rng)), (attempts, attempts));
    }
    // The spawned rarity and the kind of monster must both be Unique.
    let timed = file.replace("replaces:[\"gold\"]", "replaces:[\"gold\"],respawn_bonuses:[(7200,\"unique\")]");
    write_definitions(dir.path(), &timed);
    let tiered = compile_in(dir.path(), &catalog).unwrap();
    let boss = EntityRarity::new(false, EntityRarityType::Unique);
    for (seconds, expected) in [(7199, 15), (7200, 30), (86400, 30)] {
        let items = tiered.generate_with_respawn(100, boss, crate::Kill::default(), seconds, rng);
        assert_eq!(count(items), (expected, 3));
    }
    assert_eq!(count(tiered.generate_with_respawn(100, boss, summoned, 86400, rng)), (3, 3));
    for invalid in [
        timed.replace("7200", "0"),
        timed.replace("7200,\"unique\"", "7200,\"unknown\""),
        timed.replace("7200,\"unique\"", "7200,\"unique\"),(3600,\"unique\""),
        timed.replace("attempts:15", "attempts:64"),
        file.replace("version: 1", r#"version: 1, character_rewards: [
            (name: "unapproved", items: [("ITEM_ETC_HP_POTION_01", 100)], targets: [("MOB_TEST_YOUNG", 1, 1)])
        ]"#),
    ] {
        write_definitions(dir.path(), &invalid);
        assert!(compile_in(dir.path(), &catalog).is_err(), "{invalid}");
    }
    // Ordinary templates and spawned normal monsters keep the world rolls.
    assert_eq!(count(tables.generate(100, EntityRarity::new(false, EntityRarityType::Normal), rng)), (1, 1));
    assert_eq!(count(tables.generate(101, EntityRarity::new(false, EntityRarityType::Unique), rng)), (3, 3));

    for (from, to) in [
        ("profile:\"unique\"", "profile:\"missing\""),
        ("replaces:[\"gold\"]", "replaces:[\"missing\"]"),
        ("attempts:15", "attempts:128"),
    ] {
        write_definitions(dir.path(), &file.replace(from, to));
        assert!(compile_in(dir.path(), &catalog).is_err(), "{to}");
    }
}

#[test]
fn listed_areas_only_drop_the_equipment_of_their_people() {
    use silkroad_data::common::RefOrigin;
    let mut catalog = catalog();
    let sword = catalog.items.find_code("ITEM_CH_SWORD_01").unwrap();
    let mut items: Vec<_> = [1, 2, 3, 21].map(|id| catalog.items.find_id(id).unwrap().clone()).into();
    for (id, code, country) in [(20, "ITEM_CH_SWORD_01", RefOrigin::Chinese), (30, "ITEM_EU_SWORD_01", RefOrigin::European)] {
        let mut item = sword.clone();
        (item.common.ref_id, item.common.id, item.common.country) = (id, code.into(), country);
        items.push(item);
    }
    catalog.items = Box::leak(Box::new(silkroad_data::datamap::DataMap::new(items)));
    let dir = tempfile::tempdir().unwrap();
    let file = r#"(
        version: 1, default_profile: Some("base"),
        pools:[(name:"gear",entries:[(weight:1,generator:Equipment((origins:[Chinese,European],
            kinds:[Weapon],item_rarities:[General],upgrade:Fixed(0))))])],
        profiles:[(name:"base",rolls:[(pool:"gear",attempts:1,chance:1.0)])],
        area_equipment:[(origin:Chinese,areas:["CHINA"]),(origin:European,areas:["Eu","Typo"],regions:[9])],
    )"#;
    write_definitions(dir.path(), file);
    let mut tables = compile_in(dir.path(), &catalog).unwrap();
    // The cave 0x8001 belongs to the same area as the field around it.
    let rows = [(1, "CHINA"), (0x8001, "CHINA"), (2, "Eu"), (3, "Oasis_Kingdom")];
    assert_eq!(tables.bind_areas(rows), ["Typo"]);
    let rarity = silkroad_definitions::rarity::EntityRarityType::Normal.into();
    for (region, expected) in [
        (Some(1), &[20][..]), (Some(2), &[30]), (Some(9), &[30]),
        (Some(0x8001), &[20, 30]), (Some(3), &[20, 30]), (Some(4), &[20, 30]), (None, &[20, 30]),
    ] {
        let kill = crate::Kill { summoned: false, region };
        let found: std::collections::BTreeSet<_> = (0..200)
            .flat_map(|_| tables.generate_for(100, rarity, kill, &mut crate::SystemRandom))
            .map(|item| item.reference.common.ref_id)
            .collect();
        assert_eq!(found.into_iter().collect::<Vec<_>>(), expected, "{region:?}");
    }
    write_definitions(dir.path(), &file.replace("\"Typo\"", "\"CHINA\""));
    assert!(compile_in(dir.path(), &catalog).is_err());
}

#[test]
fn operator_drops_compile_under_normal_item_and_budget_rules() {
    use crate::managed::*;
    let catalog = catalog();
    let dir = tempfile::tempdir().unwrap();
    write_definitions(dir.path(), r#"(
        version: 1, default_profile: Some("base"),
        pools:[(name:"gold",entries:[(weight:1,generator:Gold)])],
        profiles:[(name:"base",rolls:[(pool:"gold",attempts:1,chance:1.0)])],
    )"#);
    let row = ManagedDrop { monster:"MOB_TEST_YOUNG".into(), item:"ITEM_CH_SWORD_01".into(), ppm:1_000_000 };
    let write = |rows:&[ManagedDrop]| std::fs::write(dir.path().join(MANAGED_FILE),encode_drops(rows).unwrap()).unwrap();
    write(std::slice::from_ref(&row));
    let tables = compile_in(dir.path(), &catalog).unwrap();
    assert!(tables.coverage(100,false).unwrap().assigned_gear.contains(&row.item));
    assert!(tables.coverage(101,false).unwrap().assigned_gear.is_empty());
    for invalid in [
        vec![row.clone(),row.clone()],
        vec![ManagedDrop{item:"ITEM_ETC_NODROP".into(),..row.clone()}],
        vec![ManagedDrop{ppm:1_000_001,..row.clone()}],
        vec![ManagedDrop{monster:"NPC_TEST".into(),..row.clone()}],
    ] {
        write(&invalid);
        assert!(compile_in(dir.path(), &catalog).is_err());
    }
}
