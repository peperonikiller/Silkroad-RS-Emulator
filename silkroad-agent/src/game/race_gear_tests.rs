//! Every weapon, shield, armour piece and accessory of the real client data up to level 110, for
//! both races and genders. All faults are collected and shown in one table.
use super::attack::{check_hands, Attack};
use super::combat_stats::compute_player_combat_stats;
use super::equipment::{plan_move, Wearer};
use super::sets::Worn;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::StatPoints;
use crate::world::WorldData;
use silkroad_data::common::RefOrigin;
use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::type_id::{ObjectEquippable, ObjectWeaponType};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, Race, Stats};
use silkroad_protocol::inventory::InventoryOperationError as Error;
use std::collections::{BTreeMap, BTreeSet};

const LEVEL: u8 = 110;

/// Kind of fault, with the number of cases and the first few of them.
#[derive(Default)]
struct Faults(BTreeMap<String, Vec<String>>);

impl Faults {
    fn check(&mut self, right: bool, what: &str, case: impl Into<String>) {
        if !right {
            self.0.entry(what.into()).or_default().push(case.into());
        }
    }

    fn table(&self) -> String {
        self.0.iter().map(|(what, cases)| {
            format!("{what}\t{}\t{}\n", cases.len(), cases.iter().take(12).cloned().collect::<Vec<_>>().join(" "))
        }).collect()
    }
}

fn load() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
}

fn new(reference: &'static RefItemData) -> Item {
    let type_data = if reference.max_stack_size > 1 {
        ItemTypeData::Consumable { amount: 50 }
    } else {
        ItemTypeData::Equipment { upgrade_level: 0, durability: None }
    };
    Item { magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, type_data, variance: Some(0x2108_4210) }
}

fn slot(raw: u8) -> MainInventorySlot {
    MainInventorySlot::from_raw(raw).unwrap()
}

/// The race of the type, and where the piece is worn.
fn place(item: &RefItemData) -> Option<(Race, u8)> {
    let TypeId(3, 1, class, part) = item.common.type_id else { return None };
    let armour = |part: u8| [0, 2, 1, 4, 3, 5].get(usize::from(part) - 1).copied();
    Some(match (class, part) {
        (1..=3, _) => (Race::Chinese, armour(part)?),
        (9..=11, _) => (Race::European, armour(part)?),
        (4, 1) => (Race::Chinese, 7),
        (4, 2) => (Race::European, 7),
        (5, 1..=3) => (Race::Chinese, 8 + part),
        (12, 1..=3) => (Race::European, 8 + part),
        (6, 2..=6) => (Race::Chinese, 6),
        (6, 7..=15) => (Race::European, 6),
        _ => return None,
    })
}

fn gear() -> impl Iterator<Item = (&'static RefItemData, Race, u8)> {
    WorldData::items().iter().filter(|item| item.common.service && item.equip_requirements.level <= LEVEL)
        // European armour asks for a mastery instead of a level. Nobody has one above the level cap.
        .filter(|item| item.equip_requirements.masteries().map(|(_, level)| level).min().is_none_or(|level| level <= LEVEL))
        // One picture for six pieces in the window of the Goods Suppliers. Nobody receives it.
        .filter(|item| !item.common.id.contains("_DEFENSESET_"))
        .filter_map(|item| place(item).map(|(race, slot)| (item, race, slot)))
}

fn other(race: Race) -> Race {
    if race == Race::Chinese { Race::European } else { Race::Chinese }
}

fn name(race: Race) -> &'static str {
    if race == Race::Chinese { "Chinese" } else { "European" }
}

fn model(race: Race, woman: bool) -> &'static str {
    match (race, woman) {
        (Race::Chinese, false) => "CHAR_CH_MAN_ADVENTURER",
        (Race::Chinese, true) => "CHAR_CH_WOMAN_ADVENTURER",
        (_, false) => "CHAR_EU_MAN_NOBLE",
        (_, true) => "CHAR_EU_WOMAN_NOBLE",
    }
}

/// Every mastery of the race at this level.
fn trained(race: Race, level: u8) -> MasteryKnowledge {
    let ids = if race == Race::Chinese { 257..=276 } else { 513..=518 };
    MasteryKnowledge::new(&ids.map(|id| (id, level)).collect::<Vec<_>>())
}

fn genders(item: &RefItemData) -> &'static [bool] {
    match item.biological_type {
        RefBiologicalType::Male => &[false],
        RefBiologicalType::Female => &[true],
        _ => &[false, true],
    }
}

/// The plain weapon of this type with the lowest level.
fn plain_weapon(kind: ObjectWeaponType) -> &'static RefItemData {
    gear().map(|(item, ..)| item)
        .filter(|item| item.common.type_id == TypeId(3, 1, 6, kind.into()) && item.rarity == RefItemRarity::General)
        .min_by_key(|item| (item.equip_requirements.level, item.common.ref_id)).unwrap()
}

fn mean(low: f32, high: f32) -> f32 {
    (low + high) / 2.
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_piece_can_be_worn_by_its_own_race_only_and_counts() {
    load();
    let mut faults = Faults::default();
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let points = StatPoints::new(Stats::new_preallocated(100, 100), 0);
    for (item, race, at) in gear() {
        let code = item.common.id.to_string();
        let kind = match item.rarity {
            RefItemRarity::General => "normal",
            RefItemRarity::Set => "set",
            RefItemRarity::Seal => "seal",
            _ => "other rare",
        };
        *counts.entry((name(race), kind)).or_default() += 1;
        let origin = if race == Race::Chinese { RefOrigin::Chinese } else { RefOrigin::European };
        faults.check(item.common.country == origin, "type and country differ", &code);
        let level = item.equip_requirements.level.max(1);
        let known = trained(race, LEVEL);
        let mut bag = PlayerInventory::for_test(45);
        if at == 7 {
            // A shield goes with a one-handed weapon.
            let hand = if race == Race::Chinese { ObjectWeaponType::Sword } else { ObjectWeaponType::OneHandSword };
            bag.set_item(slot(6), new(plain_weapon(hand))).unwrap();
        }
        let before = compute_player_combat_stats(LEVEL, &points, Some(&bag), None, None);
        bag.set_item(slot(17), new(item)).unwrap();
        let equip = |bag: &PlayerInventory, race, woman, level, known: Option<&MasteryKnowledge>| {
            plan_move(&mut bag.preview(), Wearer::from_model(level, race, model(race, woman), known), slot(17), slot(at), 1).map(|_| ())
        };
        let own = genders(item);
        for &woman in own {
            let result = equip(&bag, race, woman, level, Some(&known));
            faults.check(result.is_ok(), "own race cannot wear it", format!("{code}:{result:?}"));
            let foreign = equip(&bag, other(race), woman, LEVEL, Some(&trained(other(race), LEVEL)));
            faults.check(matches!(foreign, Err(Error::DifferentRegion)), "other race is not refused", format!("{code}:{foreign:?}"));
            if level > 1 {
                let early = equip(&bag, race, woman, level - 1, Some(&known));
                faults.check(matches!(early, Err(Error::TooLowLevel)), "not refused below its level", format!("{code}:{early:?}"));
            }
            if let Some(least) = item.equip_requirements.masteries().map(|(_, level)| level).filter(|&level| level > 0).min() {
                let early = equip(&bag, race, woman, LEVEL, Some(&trained(race, least - 1)));
                faults.check(matches!(early, Err(Error::TooLowLevel)), "not refused below its mastery", format!("{code}:{early:?}"));
                // One of them is enough, at exactly the level that the item names.
                let just = equip(&bag, race, woman, LEVEL, Some(&trained(race, least)));
                faults.check(just.is_ok(), "refused with its mastery", format!("{code}:{just:?}"));
            }
        }
        if let [only] = own {
            let wrong = equip(&bag, race, !only, LEVEL, Some(&known));
            faults.check(matches!(wrong, Err(Error::DifferentSex)), "other gender is not refused", format!("{code}:{wrong:?}"));
        }
        // On, compared, and off again.
        let who = Wearer::from_model(LEVEL, race, model(race, own[0]), Some(&known));
        if plan_move(&mut bag, who, slot(17), slot(at), 1).is_err() {
            continue;
        }
        let worn = compute_player_combat_stats(LEVEL, &points, Some(&bag), None, None);
        let bonus = item.bonuses(0x2108_4210, 0);
        let close = |now: f32, then: f32, by: f32| (now - then - by).abs() < 0.02 + now.abs() * 1e-5;
        faults.check(close(worn.phy_atk_max, before.phy_atk_max, bonus.physical_attack[1])
            && close(worn.mag_atk_max, before.mag_atk_max, bonus.magical_attack[1])
            && close(worn.phy_def, before.phy_def, bonus.physical_defense)
            && close(worn.mag_def, before.mag_def, bonus.magical_defense)
            && close(worn.phy_abs, before.phy_abs, bonus.physical_absorption)
            && close(worn.mag_abs, before.mag_abs, bonus.magical_absorption)
            && close(worn.hit_rate, before.hit_rate, bonus.hit)
            && close(worn.parry_rate, before.parry_rate, bonus.parry)
            && close(worn.block_ratio, before.block_ratio, bonus.block)
            && worn.crit_ratio == before.crit_ratio.max(bonus.critical), "stats do not follow the item", &code);
        let gives = match at {
            6 => mean(bonus.physical_attack[0], bonus.physical_attack[1]) + mean(bonus.magical_attack[0], bonus.magical_attack[1]),
            9..=12 => bonus.physical_absorption.min(bonus.magical_absorption),
            _ => bonus.physical_defense.min(bonus.magical_defense),
        };
        faults.check(gives > 0., "gives nothing", &code);
        let off = plan_move(&mut bag, who, slot(at), slot(20), 1);
        faults.check(off.is_ok(), "cannot be taken off", &code);
        let after = compute_player_combat_stats(LEVEL, &points, Some(&bag), None, None);
        faults.check([after.phy_atk_max, after.mag_atk_max, after.phy_def, after.mag_def, after.phy_abs, after.mag_abs,
            after.hit_rate, after.parry_rate, after.block_ratio, after.crit_ratio]
            == [before.phy_atk_max, before.mag_atk_max, before.phy_def, before.mag_def, before.phy_abs, before.mag_abs,
            before.hit_rate, before.parry_rate, before.block_ratio, before.crit_ratio], "stats stay after taking it off", &code);
    }
    println!("pieces checked: {counts:?}");
    assert!(faults.0.is_empty(), "\n{}", faults.table());
}

fn hits(skill: &RefSkillData) -> bool {
    skill.params.iter().any(|param| matches!(param, SkillParam::Attack { .. }))
}

/// Skills that a player learns from this mastery and strikes with.
fn strikes(race: Race) -> Vec<&'static RefSkillData> {
    let ids = if race == Race::Chinese { 257..=276 } else { 513..=518 };
    WorldData::skills().iter().filter(|skill| skill.sp > 0 && hits(skill))
        .filter(|skill| skill.mastery.is_some_and(|id| ids.contains(&u32::from(id.get())))).collect()
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_weapon_strikes_and_the_other_hand_follows_it() {
    load();
    use ObjectWeaponType::*;
    let mut faults = Faults::default();
    let mut counts: BTreeMap<(&str, u8), usize> = BTreeMap::new();
    let ammunition = |part: u8| WorldData::items().iter()
        .find(|item| item.common.service && item.common.type_id == TypeId(3, 3, 4, part)).unwrap();
    let shield = |race: Race| gear().filter(|(item, of, at)| *of == race && *at == 7 && item.rarity == RefItemRarity::General)
        .min_by_key(|(item, ..)| item.equip_requirements.level).unwrap().0;
    for race in [Race::Chinese, Race::European] {
        let known = trained(race, LEVEL);
        let who = Wearer::from_model(LEVEL, race, model(race, false), Some(&known));
        let skills = strikes(race);
        let (one_handed, shooter) = if race == Race::Chinese { (Sword, Bow) } else { (OneHandSword, Crossbow) };
        for (item, _, _) in gear().filter(|(_, of, at)| *of == race && *at == 6) {
            let code = item.common.id.to_string();
            let kind = ObjectWeaponType::try_from(item.common.type_id.3).unwrap();
            *counts.entry((name(race), kind.into())).or_default() += 1;
            let with_shield = matches!(kind, Sword | Blade | OneHandSword | WarlockStaff | ClericRod);
            let mut bag = PlayerInventory::for_test(45);
            bag.set_item(slot(6), new(plain_weapon(one_handed))).unwrap();
            bag.set_item(slot(7), new(shield(race))).unwrap();
            bag.set_item(slot(17), new(item)).unwrap();
            faults.check(plan_move(&mut bag, who, slot(17), slot(6), 1).is_ok(), "cannot replace a sword and shield", &code);
            faults.check(bag.get_item_at(slot(7)).is_some() == with_shield, "the shield does not follow the weapon", &code);
            faults.check(bag.items().count() == 3, "a piece is lost", &code);
            // Ammunition of the bow or crossbow.
            let mut bag = PlayerInventory::for_test(45);
            bag.set_item(slot(6), new(plain_weapon(shooter))).unwrap();
            bag.set_item(slot(7), new(ammunition(if race == Race::Chinese { 1 } else { 2 }))).unwrap();
            bag.set_item(slot(17), new(item)).unwrap();
            faults.check(plan_move(&mut bag, who, slot(17), slot(6), 1).is_ok(), "cannot replace a loaded bow", &code);
            faults.check(bag.get_item_at(slot(7)).is_some() == (kind == shooter), "the ammunition does not follow the weapon", &code);
            // The other hand on top of the weapon.
            for (part, fits) in [(shield(race), with_shield), (ammunition(1), kind == Bow), (ammunition(2), kind == Crossbow)] {
                let mut bag = PlayerInventory::for_test(45);
                bag.set_item(slot(6), new(item)).unwrap();
                bag.set_item(slot(17), new(part)).unwrap();
                let amount = if part.max_stack_size > 1 { 50 } else { 1 };
                faults.check(plan_move(&mut bag, who, slot(17), slot(7), amount).is_ok() == fits, "wrong other hand", format!("{code}+{}", part.common.id));
            }
            let mut bag = PlayerInventory::for_test(45);
            bag.set_item(slot(6), new(item)).unwrap();
            match Attack::find_attack_for_player(&bag) {
                Ok(skill) => {
                    faults.check(check_hands(skill, &bag).is_ok(), "its basic attack refuses it", &code);
                    faults.check(hits(skill), "its basic attack does nothing", &code);
                },
                Err(error) => faults.check(false, "no basic attack", format!("{code}:{error}")),
            }
            let named = |skill: &&&RefSkillData| skill.weapon_requirements.iter().flatten().any(|weapon| *weapon == kind)
                || skill.params.iter().any(|param| matches!(param, SkillParam::RequiredItem(ObjectEquippable::Weapon(weapon)) if *weapon == kind));
            let fit = skills.iter().filter(named).filter(|skill| check_hands(skill, &bag).is_ok()).count();
            faults.check(fit > 0, "no skill of its masteries accepts it", &code);
            faults.check(item.range.is_some(), "no range", &code);
        }
    }
    println!("weapons checked by type: {counts:?}");
    assert!(faults.0.is_empty(), "\n{}", faults.table());
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn armour_kinds_mix_as_in_the_client_and_sets_can_be_worn_whole() {
    load();
    let mut faults = Faults::default();
    let mut pairs = 0;
    for race in [Race::Chinese, Race::European] {
        let known = trained(race, LEVEL);
        for woman in [false, true] {
            let who = Wearer::from_model(LEVEL, race, model(race, woman), Some(&known));
            // One chest and one leg piece of every degree and kind.
            let mut pieces: BTreeMap<(u8, u8, u8), &'static RefItemData> = BTreeMap::new();
            for (item, ..) in gear().filter(|(item, of, at)| *of == race && matches!(at, 1 | 4) && genders(item).contains(&woman)) {
                let TypeId(_, _, class, part) = item.common.type_id;
                pieces.entry((item.combat.degree(), class, part)).or_insert(item);
            }
            for (&(degree, class, _), chest) in pieces.iter().filter(|(key, _)| key.2 == 3) {
                for (&(_, legs_class, _), legs) in pieces.iter().filter(|(key, _)| key.0 == degree && key.2 == 4) {
                    let mut bag = PlayerInventory::for_test(45);
                    bag.set_item(slot(1), new(chest)).unwrap();
                    bag.set_item(slot(17), new(legs)).unwrap();
                    let cloth = |class| matches!(class, 1 | 9);
                    let result = plan_move(&mut bag, who, slot(17), slot(4), 1);
                    let right = if cloth(class) == cloth(legs_class) { result.is_ok() } else { matches!(result, Err(Error::IncompatibleArmor)) };
                    faults.check(right, "wrong mix", format!("{}+{}", chest.common.id, legs.common.id));
                    pairs += 1;
                }
            }
        }
    }
    let mut sets: BTreeMap<(u8, &str, bool), BTreeMap<u8, &'static RefItemData>> = BTreeMap::new();
    for (item, race, at) in gear().filter(|(item, ..)| item.combat.set_id != 0) {
        for &woman in genders(item) {
            sets.entry((item.combat.set_id, name(race), woman)).or_default().entry(at).or_insert(item);
        }
    }
    let mut whole = 0;
    for ((set, race, woman), pieces) in &sets {
        let race = if *race == "Chinese" { Race::Chinese } else { Race::European };
        let known = trained(race, LEVEL);
        let who = Wearer::from_model(LEVEL, race, model(race, *woman), Some(&known));
        let mut bag = PlayerInventory::for_test(45);
        if pieces.contains_key(&7) && !pieces.contains_key(&6) {
            let hand = if race == Race::Chinese { ObjectWeaponType::Sword } else { ObjectWeaponType::OneHandSword };
            bag.set_item(slot(6), new(plain_weapon(hand))).unwrap();
        }
        for (&at, item) in pieces {
            bag.set_item(slot(17), new(item)).unwrap();
            let result = plan_move(&mut bag, who, slot(17), slot(at), 1);
            faults.check(result.is_ok(), "a set cannot be worn whole", format!("set {set}: {}: {result:?}", item.common.id));
            bag.remove_from_slot(slot(17));
        }
        // The second ring is the same item again.
        if pieces.contains_key(&11) {
            bag.set_item(slot(17), new(pieces[&11])).unwrap();
            faults.check(plan_move(&mut bag, who, slot(17), slot(12), 1).is_ok(), "no second ring", format!("set {set}"));
        }
        let (first, any) = pieces.first_key_value().unwrap();
        // The client data gives no effect to the first twelve sets and to the single weapons and shields.
        if !matches!(set, 13..=38) {
            faults.check(Worn::of(&bag).reinforce(&new(pieces.first_key_value().unwrap().1)) == 0, "an effect from nowhere", format!("set {set}"));
            continue;
        }
        whole += 1;
        let worn = |bag: &PlayerInventory| (Worn::of(bag).reinforce(&new(any)), Worn::of(bag).resist());
        let full = worn(&bag);
        faults.check(full.0 > 0, "a whole set has no effect", format!("set {set} {}", name(race)));
        bag.set_durability(slot(*first), 0);
        faults.check(worn(&bag) == full, "a broken piece does not count", format!("set {set}"));
        bag.remove_from_slot(slot(*first));
        faults.check(worn(&bag) != full, "a missing piece changes nothing", format!("set {set} {}", name(race)));
    }
    println!("armour pairs {pairs}, whole sets {whole} of {}: {:?}", sets.len(), sets.iter().map(|(k, v)| (k.0, k.1, k.2, v.len())).collect::<Vec<_>>());
    assert!(faults.0.is_empty(), "\n{}", faults.table());
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_shops_sell_every_kind_without_a_gap() {
    load();
    let mut faults = Faults::default();
    // Per shop and per race: kind (with gender) and degrees for plain gold.
    let mut stock: BTreeMap<(String, &str), BTreeMap<(u8, u8, String), BTreeSet<u8>>> = BTreeMap::new();
    let mut offers = 0;
    for line in include_str!("../../data/npc-shops-1696.tsv").lines().skip(1) {
        let cell: Vec<&str> = line.split('\t').collect();
        let (npc, tab, at): (u32, u8, u8) = (cell[0].parse().unwrap(), cell[1].parse().unwrap(), cell[2].parse().unwrap());
        let Some(offer) = WorldData::get_npc_shop_item(npc, tab, at) else { continue };
        let Some(item) = WorldData::items().find_id(offer.item_id) else {
            faults.check(false, "sells an unknown item", line);
            continue;
        };
        let Some((race, _)) = place(item) else { continue };
        offers += 1;
        let shop = WorldData::character_code(npc).unwrap().to_owned();
        faults.check(item.common.service, "sells a disabled item", format!("{shop}:{}", item.common.id));
        let level = item.equip_requirements.level;
        faults.check(level <= LEVEL, "sells gear above the level cap", format!("{shop}:{}", item.common.id));
        // The storage keepers have the honour goods of both races.
        let native = offer.honor_points == 0 && ["NPC_CH_", "NPC_WC_"].iter().any(|town| shop.starts_with(town));
        let west = offer.honor_points == 0 && ["NPC_EU_", "NPC_CA_"].iter().any(|town| shop.starts_with(town));
        faults.check(!(native && race == Race::European || west && race == Race::Chinese), "sells gear of the other race",
            format!("{shop}:{}", item.common.id));
        if offer.gold == 0 || !offer.tokens.is_empty() || item.rarity != RefItemRarity::General {
            continue;
        }
        for &woman in genders(item) {
            let gender = if genders(item).len() == 2 { "" } else if woman { "woman" } else { "man" };
            let TypeId(_, _, class, part) = item.common.type_id;
            for key in [shop.clone(), "every town".into()] {
                stock.entry((key, name(race))).or_default().entry((class, part, gender.into())).or_default().insert(item.combat.degree());
            }
        }
    }
    let gapless = |degrees: &BTreeSet<u8>| usize::from(degrees.last().unwrap() - degrees.first().unwrap()) + 1 == degrees.len();
    let mut lines = Vec::new();
    for ((shop, race), kinds) in &stock {
        let ranges: BTreeSet<_> = kinds.values().map(|degrees| (*degrees.first().unwrap(), *degrees.last().unwrap())).collect();
        lines.push(format!("{shop} {race}: {} kinds, degrees {ranges:?}", kinds.len()));
        for (kind, degrees) in kinds {
            faults.check(gapless(degrees), "a gap in the degrees", format!("{shop} {race} {kind:?} {degrees:?}"));
            if shop == "every town" {
                faults.check(degrees.iter().copied().eq(1..=11), "not every degree is sold", format!("{race} {kind:?} {degrees:?}"));
            }
        }
        if shop == "every town" {
            // Weapons, a shield, three accessories, and three kinds of six pieces for two genders.
            let kinds_of_weapon = if *race == "Chinese" { 5 } else { 9 };
            faults.check(kinds.len() == kinds_of_weapon + 1 + 3 + 36, "a kind is not sold", format!("{race}: {}", kinds.len()));
        }
    }
    println!("{offers} offers of gear\n{}", lines.join("\n"));
    assert!(faults.0.is_empty(), "\n{}", faults.table());
}
