//! 1.696 Y window equipment reinforcement. Work on a copy so an invalid
//! combination or failed inventory commit can never partially change gear.
use super::stones;
use crate::comp::status::ActiveStatusEffects;
use crate::world::WorldData;
use rand::{Rng, RngExt};
use silkroad_data::itemdata::{RefItemData, RefItemRarity};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_data::DataEntry;
use silkroad_definitions::TypeId;
use silkroad_game_base::{
    reinforce_chance_basis_points, resolve_reinforce_failure, Inventory, Item, ItemTypeData, ENCHANT_FAIL_DESTROY,
    ENCHANT_FAIL_DOWNGRADE, ENCHANT_FAIL_MAXDUR_LOSS, ENCHANT_FAIL_OPT_RESET,
};

/// A rejected request returns None instead. A valid failure may remove
/// the item. All materials are spent except a proof stone on success.
pub(super) struct Outcome {
    pub item: Option<Item>,
    pub success: bool,
    pub fail_mask: u32,
    pub consume_proof: bool,
}

impl Outcome {
    fn success(item: Item) -> Self {
        Self {
            item: Some(item),
            success: true,
            fail_mask: 0,
            consume_proof: false,
        }
    }

    fn destroyed() -> Self {
        Self {
            item: None,
            success: false,
            fail_mask: ENCHANT_FAIL_DESTROY,
            consume_proof: false,
        }
    }
}

fn skill_bonus(skill: &RefSkillData) -> Option<u8> {
    // PARAM_ALCU is "Alchemy probability". The same Premium row can also
    // have an unrelated "luck" tag, which must not be counted twice.
    skill.params.iter().find_map(|param| match param {
        SkillParam::Extension { tag, values } if tag == "alcu" => u8::try_from(*values.first()?).ok(),
        _ => None,
    })
}

pub(super) fn player_bonus(inventory: &Inventory, effects: Option<&ActiveStatusEffects>) -> u8 {
    // MATTR_AVATAR_LUCK and its three distinct additional options are
    // worth one each. A duplicated option must not inflate a roll.
    let mut luck = 0u8;
    for (_, item) in inventory.equipment_items() {
        if !matches!(item.reference.common.type_id, TypeId(3, 1, 13, _)) {
            continue;
        }
        for &word in item.magic_options() {
            let id = word as u32;
            if (373..=376).contains(&id) && word >> 32 > 0 {
                luck |= 1 << (id - 373);
            }
        }
    }
    let premium = effects
        .into_iter()
        .flat_map(|effects| &effects.buffs)
        .filter(|buff| buff.remaining_ms != 0)
        .filter_map(|buff| WorldData::skills().find_id(buff.skill_id).and_then(skill_bonus))
        .max()
        .unwrap_or(0);
    premium.saturating_add(luck.count_ones() as u8)
}

pub(super) fn matches_category(category: u8, masks: [isize; 3]) -> bool {
    masks
        .into_iter()
        .any(|value| value > 0 && (value as u32).to_be_bytes().contains(&category))
}

fn ordinary_gear(reference: &RefItemData) -> bool {
    matches!(
        reference.common.type_id,
        TypeId(3, 1, 1..=3 | 9..=11, 1..=6)
            | TypeId(3, 1, 4, 1..=2)
            | TypeId(3, 1, 5 | 12, 1..=3)
            | TypeId(3, 1, 6, 2..=15)
    ) && reference.combat.item_class > 0
        && !reference.code().starts_with("ITEM_LEVEL_")
}

fn valid_rates(reference: &RefItemData) -> bool {
    // Reject sentinels and malformed tables before spending any ingredient.
    reference.params[1..]
        .iter()
        .all(|&word| u32::try_from(word).is_ok_and(|value| value.to_be_bytes().iter().all(|&pct| pct <= 100)))
}

fn classic_recipe(target: &RefItemData, recipe: &RefItemData, powder: Option<&RefItemData>) -> bool {
    let degree = target.combat.degree();
    if !ordinary_gear(target)
        || degree > 11
        || !matches_category(
            target.common.type_id.2,
            [recipe.params[0], recipe.extra_params[0], recipe.extra_params[1]],
        )
    {
        return false;
    }
    // RefReinforceLimitDegree lists the incomplete recipe for D1..8
    // and the numbered grades for their own degree only.
    if recipe.common.type_id.3 == 9 {
        if recipe.code().rsplit('_').next().and_then(|s| s.parse::<u8>().ok()) != Some(degree) {
            return false;
        }
    } else if recipe.code().contains("_LEVEL_REINFORCE_") && degree > 8 {
        return false;
    }
    powder.is_none_or(|powder| {
        powder.common.service
            && powder.common.type_id == TypeId(3, 3, 10, 2)
            && powder.params[0] == isize::from(degree)
            && valid_rates(powder)
    })
}

fn advanced(mut target: Item, recipe: &RefItemData) -> Option<Outcome> {
    let grade = u8::try_from(recipe.extra_params[3]).ok()?;
    let sealed = matches!(
        target.reference.rarity,
        RefItemRarity::Seal | RefItemRarity::Set | RefItemRarity::Roc
    );
    if target.advanced != 0
        || !matches!(grade, 1 | 2)
        || recipe.extra_params[2] != isize::from(grade)
        || target.reference.combat.degree() != recipe.combat.item_class
        || recipe.rarity
            != if sealed {
                RefItemRarity::Seal
            } else {
                RefItemRarity::Blue
            }
        || !classic_recipe(target.reference, recipe, None)
    {
        return None;
    }
    // One guaranteed application is the local rule. Retain the separate
    // binding across failures so it never changes the ordinary roll index.
    target.advanced = grade;
    Some(Outcome::success(target))
}

fn set_grade(item: &mut Item, grade: u8) {
    let durability = item
        .type_data
        .durability()
        .map(|old| old.min(item.max_durability().max(1)));
    item.type_data = ItemTypeData::Equipment {
        upgrade_level: grade,
        durability,
    };
}

fn damage_durability(magic: &mut Vec<u64>, capacity: usize, amount: u8) -> bool {
    // MATTR_DEC_MAXDUR tiers in MagicOption. Local policy accumulates
    // a first-tier roll per unprotected penalty, capped at 50%.
    let slot = magic.iter().position(|word| (1..=3).contains(&(*word as u32)));
    let old = slot.map_or(0, |i| magic[i] >> 32);
    if old >= 50 || (slot.is_none() && magic.len() == capacity) {
        return false;
    }
    let percent = (old + u64::from(amount)).min(50);
    let id = match percent {
        ..=20 => 1,
        21..=35 => 2,
        _ => 3,
    };
    let word = (percent << 32) | id;
    if let Some(i) = slot {
        magic[i] = word;
    } else {
        magic.push(word);
    }
    true
}

pub(super) fn relic(mut item: Item) -> Option<Outcome> {
    let level = item.type_data.upgrade_level()?.checked_add(1)?;
    set_grade(&mut item, level);
    Some(Outcome::success(item))
}

pub(super) fn apply(
    mut target: Item,
    elixir: &RefItemData,
    powder: Option<&RefItemData>,
    player_bonus_pct: u8,
    rng: &mut impl Rng,
) -> Option<Outcome> {
    let grade = target.type_data.upgrade_level()?;
    let gear = target.reference;
    if !gear.common.service || !elixir.common.service || target.broken() {
        return None;
    }
    let spirit = gear.common.type_id == TypeId(3, 1, 14, 1)
        && gear.code().contains("_NASRUN")
        && gear.params[1] == 1
        && !gear.code().starts_with("ITEM_EVENT_");
    let job = match elixir.common.type_id {
        TypeId(3, 3, 10, 1)
            if spirit && elixir.code() == "ITEM_ETC_NASRUN_ARCHEMY_UPGRADE_STONE" && powder.is_none() =>
        {
            false
        },
        TypeId(3, 3, 10, 4) if powder.is_none() => return advanced(target, elixir),
        TypeId(3, 3, 10, 1 | 9) if classic_recipe(gear, elixir, powder) => false,
        TypeId(3, 3, 10, 5)
            if matches!(gear.common.type_id, TypeId(3, 4, 1..=6, _))
                && powder.is_none()
                && (1..=5).contains(&gear.combat.item_class)
                && isize::from(gear.combat.item_class) == elixir.params[0] =>
        {
            true
        },
        _ => return None,
    };
    // Local upper limits for classic gear and job rune tables.
    let cap = if spirit { 10 } else if job { 12 } else { 15 };
    if grade >= cap || !valid_rates(elixir) {
        return None;
    }
    let mut magic = target.magic_options().to_vec();
    let protection = stones::protection(&magic);
    let chance = reinforce_chance_basis_points(
        &elixir.params,
        powder.map(|p| &p.params),
        grade,
        protection.has_lucky,
        i32::from(player_bonus_pct),
        0,
    );
    if rng.random_range(0u16..10_000) < chance {
        stones::consume_protection(&mut magic, None, protection.has_lucky);
        target.set_magic(&magic);
        set_grade(&mut target, grade + 1);
        return Some(Outcome::success(target));
    }
    if job || spirit {
        // Job runes lose one base level. Sabakun's Jewel still resets the spirit.
        set_grade(&mut target, if job { grade.saturating_sub(1) } else { 0 });
        return Some(Outcome {
            item: Some(target),
            success: false,
            fail_mask: match (grade, job) {
                (0, _) => 0,
                (_, true) => ENCHANT_FAIL_DOWNGRADE,
                (_, false) => ENCHANT_FAIL_OPT_RESET,
            },
            consume_proof: false,
        });
    }
    let mut failure = resolve_reinforce_failure(grade, rng.random_range(0..100), false, protection, true);
    if failure.destroyed {
        return Some(Outcome::destroyed());
    }
    if !target.repairable() {
        failure.consumed_steady = false;
        failure.fail_mask &= !ENCHANT_FAIL_MAXDUR_LOSS;
    }
    stones::consume_protection(&mut magic, Some(&failure), protection.has_lucky);
    if failure.fail_mask & ENCHANT_FAIL_MAXDUR_LOSS != 0
        && !damage_durability(&mut magic, target.magic.len(), rng.random_range(5..=20))
    {
        failure.fail_mask &= !ENCHANT_FAIL_MAXDUR_LOSS;
    }
    target.set_magic(&magic);
    set_grade(&mut target, failure.new_opt_level);
    Some(Outcome {
        item: Some(target),
        success: false,
        fail_mask: failure.fail_mask,
        consume_proof: false,
    })
}

/// D12+ uses enhancer and proof material families instead of classic
/// elixirs and stones. The baseline rates come from 1.696
/// RefItemUpgradeNReinforceRatio groups 4 (30%) and 8 (20%).
pub(super) fn apply_high(
    mut target: Item,
    enhancer: &RefItemData,
    extras: &[&RefItemData],
    player_bonus_pct: u8,
    rng: &mut impl Rng,
) -> Option<Outcome> {
    let gear = target.reference;
    let grade = target.type_data.upgrade_level()?;
    let degree = isize::from(gear.combat.degree());
    let max_enhancer = match enhancer.common.type_id {
        TypeId(3, 3, 10, 6) if grade < 12 => false,
        TypeId(3, 3, 10, 10) if (12..15).contains(&grade) => true,
        _ => return None,
    };
    if !gear.common.service
        || !enhancer.common.service
        || !ordinary_gear(gear)
        || target.broken()
        || target.advanced != 0
        || degree < 12
        || enhancer.params[1] != 1
        || enhancer.params[0] < 12
        || !matches_category(
            gear.common.type_id.2,
            [enhancer.params[2], enhancer.params[3], enhancer.extra_params[0]],
        )
    {
        return None;
    }
    let universal = max_enhancer || enhancer.code().ends_with("_ENHANCER_ALL_0_0");
    if (universal && degree < enhancer.params[0]) || (!universal && degree != enhancer.params[0]) {
        return None;
    }
    let mut powder = None;
    let mut proof = false;
    let class = isize::from(gear.combat.item_class);
    for extra in extras {
        if !extra.common.service {
            return None;
        }
        match extra.common.type_id {
            TypeId(3, 3, 10, 2)
                if powder.is_none()
                    && !max_enhancer
                    && extra.code().ends_with("_REINFORCE_PROB_UP_ALL_0")
                    && extra.params[0] >= 12
                    && degree >= extra.params[0]
                    && (1..=100).contains(&extra.params[1]) =>
            {
                powder = Some(extra.params[1] as u8)
            },
            TypeId(3, 3, 10, 8) if !proof && !max_enhancer && extra.params[0] == class => proof = true,
            TypeId(3, 3, 10, 11) if !proof && max_enhancer && extra.params[0] >= 34 && class >= extra.params[0] => {
                proof = true
            },
            _ => return None,
        }
    }
    let base = if max_enhancer {
        super::upgrade::rate(8, 11)?
    } else {
        let kind = match gear.common.type_id.2 {
            6 => 3,
            4 => 6,
            5 | 12 => 5,
            _ => 4,
        };
        super::upgrade::rate(4, kind)?
    };
    let percent = base
        .saturating_add(powder.unwrap_or_default())
        .saturating_add(player_bonus_pct)
        .min(100);
    if rng.random_range(0u8..100) < percent {
        set_grade(&mut target, grade + 1);
        return Some(Outcome::success(target));
    }
    if !proof {
        return Some(Outcome::destroyed());
    }
    // Protected failure drops one grade (group 5, entry 8).
    set_grade(&mut target, grade.saturating_sub(1));
    Some(Outcome {
        item: Some(target),
        success: false,
        fail_mask: if grade > 0 { ENCHANT_FAIL_DOWNGRADE } else { 0 },
        consume_proof: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use silkroad_game_base::EquipmentSlot;

    fn test_item(reference: &'static RefItemData, grade: u8) -> Item {
        Item {
            reference,
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            variance: Some(24),
            type_data: ItemTypeData::Equipment {
                upgrade_level: grade,
                durability: None,
            },
        }
    }

    fn row(kind: TypeId, class: u8, params: [isize; 4]) -> RefItemData {
        let mut cols = ["0"; 160];
        cols[0] = "1";
        cols[1] = "71";
        cols[2] = "TEST";
        let mut item: RefItemData = cols.join("\t").parse().unwrap();
        item.common.type_id = kind;
        item.combat.item_class = class;
        item.params = params;
        item
    }

    #[test]
    fn failed_job_runes_lose_one_base_level_without_resetting_the_item() {
        let mut rng = StdRng::seed_from_u64(1);
        let gear = Box::leak(Box::new(row(TypeId(3, 4, 2, 1), 1, [0; 4])));
        let rune = row(TypeId(3, 3, 10, 5), 1, [1, 0, 0, 0]);
        for grade in 0..12 {
            let mut before = test_item(gear, grade);
            before.set_magic(&[393 | (1 << 32)]);
            let failed = apply(before, &rune, None, 0, &mut rng).unwrap();
            assert!(!failed.success);
            assert_eq!(failed.fail_mask, if grade == 0 { 0 } else { ENCHANT_FAIL_DOWNGRADE });
            let after = failed.item.unwrap();
            assert_eq!(after.type_data.upgrade_level(), Some(grade.saturating_sub(1)));
            assert_eq!(after.magic_options(), before.magic_options());
            assert_eq!(after.variance, before.variance);
        }
    }

    #[test]
    fn failed_spirit_reinforcement_still_resets() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut gear = row(TypeId(3, 1, 14, 1), 1, [0, 1, 0, 0]);
        gear.common.id = "ITEM_MALL_NASRUN".into();
        let spirit = test_item(Box::leak(Box::new(gear)), 5);
        let mut jewel = row(TypeId(3, 3, 10, 1), 1, [0; 4]);
        jewel.common.id = "ITEM_ETC_NASRUN_ARCHEMY_UPGRADE_STONE".into();
        let failed = apply(spirit, &jewel, None, 0, &mut rng).unwrap();
        assert!(!failed.success);
        assert_eq!(failed.fail_mask, ENCHANT_FAIL_OPT_RESET);
        assert_eq!(failed.item.unwrap().type_data.upgrade_level(), Some(0));
    }

    #[tokio::test]
    #[ignore = "requires SILKROAD_TEST_DATABASE_URL and SILKROAD_MEDIA_PK2, temporary tables only"]
    async fn failed_job_rune_saves_the_level_sent_to_the_client_and_spends_one_rune() -> Result<(), sqlx::Error> {
        use super::super::{checkout, prepare, GoldPouch, MainInventorySlot, Operation, PlayerInventory, ReinforceResult, Reply};
        use silkroad_game_base::ChangeTracked;

        let pool = checkout::merchant_test_pool().await?;
        sqlx::query("INSERT INTO characters VALUES (1,5,NULL,0)").execute(&pool).await?;
        let items = crate::world::packed_test_items();
        let mut bag = PlayerInventory::for_test(45);
        let weapon = test_item(items.find_code("ITEM_TRADE_HUNTER_WEAPON_A_PA").unwrap(), 7);
        let mut reference = items.find_id(35142).unwrap().clone();
        reference.params[1..].fill(0); // Force failure without changing the grade or item ID.
        let rune = Item {
            reference: Box::leak(Box::new(reference)),
            type_data: ItemTypeData::Consumable { amount: 2 },
            variance: None,
            ..weapon
        };
        bag.put_item_at(MainInventorySlot::from_raw(17).unwrap(), weapon).unwrap();
        bag.put_item_at(MainInventorySlot::from_raw(18).unwrap(), rune).unwrap();
        crate::comp::inventory::save_inventory(&pool, 1, &bag.changes(), None).await?;
        let mut draft = checkout::Draft::new(&bag, GoldPouch::new(0));
        let Reply::Reinforce(ReinforceResult::Finished {
            success: 0, destroyed: Some(0), item: Some(item), slot: 17, ..
        }) = prepare(&mut draft, Operation::Reinforce, 0x11, &[17, 18], 0).unwrap()
        else { panic!("expected an intact weapon after a failed rune") };
        assert_eq!(item.equipment.plus_level, 6);
        checkout::persist_test_draft(&pool, &bag, &mut draft).await?;
        let saved: (i16, i16) = sqlx::query_as(
            "SELECT gear.upgrade_level, rune.amount FROM character_items gear JOIN character_items rune
             USING (character_id) WHERE gear.slot=17 AND rune.slot=18",
        ).fetch_one(&pool).await?;
        assert_eq!(saved, (i16::from(item.equipment.plus_level), 1));
        Ok(())
    }

    #[test]
    fn rejects_mismatches_and_keeps_advanced_bonus_on_reset() {
        let mut rng = StdRng::seed_from_u64(1);
        let sword = test_item(Box::leak(Box::new(row(TypeId(3, 1, 6, 2), 1, [0; 4]))), 3);
        let mut recipe = row(TypeId(3, 3, 10, 1), 2, [0x04000000, 0, 0, 0]);
        assert!(apply(sword, &recipe, None, 0, &mut rng).is_none());
        recipe.params[0] = 0x06000000;
        let wrong_powder = row(TypeId(3, 3, 10, 2), 2, [2, 0, 0, 0]);
        assert!(apply(sword, &recipe, Some(&wrong_powder), 0, &mut rng).is_none());
        let mut enhanced = sword;
        enhanced.advanced = 2;
        let failed = apply(enhanced, &recipe, None, 0, &mut rng).unwrap();
        assert!(!failed.success);
        assert_eq!(failed.fail_mask, ENCHANT_FAIL_OPT_RESET);
        let result = failed.item.unwrap();
        assert_eq!(result.type_data.upgrade_level(), Some(0));
        assert_eq!(result.upgrade_level(), 2);
        assert_eq!(result.variance, sword.variance);
        assert_eq!(enhanced.upgrade_level(), 5);
        recipe.params[2] = -1;
        assert!(apply(sword, &recipe, None, 100, &mut rng).is_none());
    }

    #[test]
    fn durability_penalties_advance_tiers_without_displacing_blues() {
        let blue = (4u64 << 32) | 47;
        let mut magic = vec![blue];
        assert!(!damage_durability(&mut magic, 1, 5));
        for (loss, expected, id) in [(20, 20, 1), (15, 35, 2), (20, 50, 3)] {
            assert!(damage_durability(&mut magic, 2, loss));
            assert_eq!(magic, [blue, (expected << 32) | id]);
        }
        assert!(!damage_durability(&mut magic, 2, 5));
    }

    #[test]
    fn avatar_luck_requires_equipped_distinct_options() {
        let mut avatar = test_item(Box::leak(Box::new(row(TypeId(3, 1, 13, 1), 1, [0; 4]))), 0);
        avatar.set_magic(&[(1u64 << 32) | 373, (1u64 << 32) | 373, (1u64 << 32) | 376, 374]);
        let mut inv = Inventory::new(20);
        inv.put_item_at(inv.slot_from_raw(17).unwrap(), avatar).unwrap();
        assert_eq!(player_bonus(&inv, None), 0);
        inv.put_item_at(EquipmentSlot::Extra13.into(), avatar).unwrap();
        assert_eq!(player_bonus(&inv, None), 2);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_classic_recipes_and_advanced_grades() {
        let items = crate::world::packed_test_items();
        let get = |id| items.find_id(id).unwrap();
        let mut rng = StdRng::seed_from_u64(2);
        assert_eq!(get(3679).params, [100663296, 841489939, 286331153, 286002188]);
        assert_eq!(get(3683).params, [1, 1009262098, 303174162, 303174162]);
        assert_eq!(get(39016).params, [1, 840832008, 134744072, 134744072]);
        let sword = test_item(get(71), 0);
        let upgraded = apply(sword, get(3679), Some(get(3683)), 0, &mut rng).unwrap();
        assert!(upgraded.success);
        assert_eq!(upgraded.item.unwrap().upgrade_level(), 1);
        assert!(apply(sword, get(3680), None, 0, &mut rng).is_none());
        assert!(apply(sword, get(3681), None, 0, &mut rng).is_none());
        // European armor and jewelry categories are stored in Param5.
        for (gear, elixir) in [(11477, 3681), (11729, 3681), (11981, 3681), (14501, 3682)] {
            let european = test_item(get(gear), 0);
            assert!(
                apply(european, get(elixir), Some(get(3683)), 0, &mut rng)
                    .unwrap()
                    .success
            );
            assert!(apply(european, get(3679), None, 0, &mut rng).is_none());
        }
        assert!(apply(sword, get(3684), None, 0, &mut rng).is_none());
        assert!(apply(sword, get(3679), Some(get(3684)), 0, &mut rng).is_none());
        assert!(apply(sword, get(39594), None, 0, &mut rng).is_none());
        assert!(apply(sword, get(39033), None, 0, &mut rng).is_some());
        let d8 = test_item(get(92), 0);
        assert!(apply(d8, get(39594), None, 0, &mut rng).is_some());
        assert!(apply(d8, get(39033), None, 0, &mut rng).is_some());
        let d9 = test_item(items.find_code("ITEM_CH_SWORD_09_A").unwrap(), 0);
        assert!(apply(d9, get(39033), None, 0, &mut rng).is_none());
        assert!(apply(d9, get(39594), None, 0, &mut rng).is_none());
        let set = test_item(items.find_code("ITEM_LEVEL_EU_DEFENSESET_M_HEAVY_01_A").unwrap(), 0);
        assert!(apply(set, get(3681), None, 0, &mut rng).is_none());
        assert!(apply(test_item(get(19227), 0), get(3679), None, 0, &mut rng).is_none());
        assert!(apply(test_item(get(71), 15), get(3679), None, 0, &mut rng).is_none());
        let rare = test_item(get(4014), 0);
        assert!(apply(rare, get(26400), None, 0, &mut rng).is_none());
        assert!(apply(sword, get(26448), None, 0, &mut rng).is_none());
        assert!(apply(rare, get(26448), None, 0, &mut rng).unwrap().success);
        let adv = apply(sword, get(26496), None, 0, &mut rng).unwrap().item.unwrap();
        assert_eq!(adv.advanced, 2);
        assert_eq!(adv.type_data.upgrade_level(), Some(0));
        assert!(apply(adv, get(26400), None, 0, &mut rng).is_none());
        let plus = apply(adv, get(3679), Some(get(3683)), 0, &mut rng)
            .unwrap()
            .item
            .unwrap();
        assert_eq!(plus.upgrade_level(), 3);
        let job = test_item(items.find_code("ITEM_TRADE_HUNTER_WEAPON_A_PA").unwrap(), 0);
        assert!(apply(job, get(35142), None, 0, &mut rng).unwrap().success);
        assert!(apply(job, get(35143), None, 0, &mut rng).is_none());
        assert!(apply(job, get(3679), None, 0, &mut rng).is_none());
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_failure_protection_and_premium_params() {
        stones::load_test_catalog();
        let items = crate::world::packed_test_items();
        let mut rng = StdRng::seed_from_u64(3);
        let mut sword = test_item(items.find_id(71).unwrap(), 7);
        let mut elixir = items.find_id(3679).unwrap().clone();
        elixir.params[1..].fill(0);
        let mut destroyed = false;
        let mut damaged = false;
        for _ in 0..32 {
            let result = apply(sword, &elixir, None, 0, &mut rng).unwrap();
            assert!(!result.success);
            match result.item {
                Some(item) => {
                    damaged = true;
                    assert!(item.max_durability() < sword.max_durability());
                    assert_eq!(item.durability(), item.max_durability());
                },
                None => destroyed = true,
            }
        }
        assert!(destroyed && damaged);
        let charge = |id: u64| (1u64 << 32) | id;
        sword.set_magic(&[charge(47), charge(53), charge(212)]);
        let kept = apply(sword, &elixir, None, 0, &mut rng).unwrap().item.unwrap();
        assert_eq!(kept.upgrade_level(), 5);
        assert_eq!(kept.magic_options().len(), 1);
        assert!(matches!(kept.magic_options()[0] as u32, 47 | 53));
        sword.set_magic(&[charge(59)]);
        let lucky = apply(sword, &elixir, None, 99, &mut rng).unwrap().item.unwrap();
        assert_eq!(lucky.upgrade_level(), 8);
        assert!(lucky.magic_options().is_empty());
        let skills = crate::world::packed_test_skills();
        assert_eq!(skill_bonus(skills.find_id(30114).unwrap()), Some(5));
        assert_eq!(skill_bonus(skills.find_id(31120).unwrap()), Some(10));
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_enhancers_and_matching_proof_stones() {
        stones::load_test_catalog();
        let items = crate::world::packed_test_items();
        let get = |id| items.find_id(id).unwrap();
        let mut rng = StdRng::seed_from_u64(4);
        let sword = test_item(get(4047), 9);
        let enhancer = get(35950);
        let proof = get(38252);
        assert!(apply(sword, get(3679), None, 0, &mut rng).is_none());
        assert!(apply_high(sword, enhancer, &[get(38253)], 0, &mut rng).is_none());
        assert!(apply_high(sword, enhancer, &[proof, proof], 0, &mut rng).is_none());
        assert!(apply_high(sword, enhancer, &[get(3683)], 0, &mut rng).is_none());
        assert!(apply_high(sword, get(42609), &[get(42610)], 0, &mut rng).is_none());
        let great = apply_high(test_item(get(4047), 12), get(42609), &[get(42610)], 100, &mut rng).unwrap();
        assert_eq!(great.item.unwrap().upgrade_level(), 13);
        assert!(!great.consume_proof);
        let mut failed = false;
        let mut success = false;
        for _ in 0..32 {
            let result = apply_high(sword, enhancer, &[proof, get(42470)], 0, &mut rng).unwrap();
            assert_eq!(result.consume_proof, !result.success);
            assert_eq!(
                result.item.unwrap().upgrade_level(),
                if result.success { 10 } else { 8 }
            );
            success |= result.success;
            failed |= !result.success;
        }
        assert!(success && failed);
    }
}
