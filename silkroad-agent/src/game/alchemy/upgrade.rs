//! Awakening, rank upgrades and relic costs in Media 1.696.
//! A missing mapping is never inferred from consecutive item IDs.
use super::*;
use crate::world::WorldData;
use pk2_sync::sync::Pk2;
use rand::RngExt;
use silkroad_data::{itemdata::RefItemData, DataEntry, DataMap, FileError};
use std::{
    collections::HashMap,
    io::{self, Read, Seek},
    sync::OnceLock,
};
use stones::catalog::table;

#[derive(Default)]
struct Tables {
    awaken: HashMap<u32, (u32, u8, u8)>,
    rank: HashMap<u32, (u32, u8)>,
    rates: HashMap<(u8, u8), u8>,
    relic: HashMap<u8, u16>,
}
static TABLES: OnceLock<Tables> = OnceLock::new();

pub(super) fn load(media: &Pk2<impl Read + Seek>) -> Result<(), FileError> {
    let mut t = Tables::default();
    for line in table(media, "refupgradeequipitem.txt")?.lines() {
        let mut row = line.split('\t').map(str::trim);
        if let (Some("1"), Some(from), Some(min), Some(to), Some(plus)) =
            (row.next(), row.next(), row.next(), row.next(), row.next())
        {
            if let (Ok(from), Ok(min), Ok(to), Ok(plus)) = (from.parse(), min.parse(), to.parse(), plus.parse()) {
                t.awaken.insert(from, (to, min, plus));
            }
        }
    }
    for line in table(media, "RefClassUpgradeEquipItem.txt")?.lines() {
        let mut row = line.split('\t').map(str::trim);
        if let (Some("1"), Some(from), Some(to), Some(min)) = (row.next(), row.next(), row.next(), row.next()) {
            if let (Ok(from), Ok(to), Ok(min)) = (from.parse(), to.parse(), min.parse()) {
                t.rank.insert(from, (to, min));
            }
        }
    }
    for line in table(media, "RefItemUpgradeNReinforceRatio.txt")?.lines() {
        let r: Vec<_> = line.split('\t').map(str::trim).collect();
        if r.len() >= 5 {
            if let (Ok(group), Ok(kind), Ok(rate)) = (r[0].parse(), r[2].parse(), r[4].parse::<u8>()) {
                if rate <= 100 {
                    t.rates.insert((group, kind), rate);
                }
            }
        }
    }
    for line in table(media, "refrelic_enhance.txt")?.lines() {
        let mut row = line.split('\t').map(str::trim);
        if let (Some("1"), Some(level), Some(cost)) = (row.next(), row.next(), row.next()) {
            if let (Ok(level), Ok(cost)) = (level.parse(), cost.parse::<u16>()) {
                if cost > 0 {
                    t.relic.insert(level, cost);
                }
            }
        }
    }
    if t.awaken.is_empty() || t.rank.is_empty() || t.rates.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Missing upgrade tables").into());
    }
    let _ = TABLES.set(t);
    Ok(())
}
pub(super) fn rate(group: u8, kind: u8) -> Option<u8> {
    TABLES.get()?.rates.get(&(group, kind)).copied()
}
pub(super) fn relic_cost(target: &Item, material: &Item) -> Option<u16> {
    let level = target.type_data.upgrade_level()?.checked_add(1)?;
    if target.reference.common.type_id != TypeId(3, 1, 15, 1)
        || !target.reference.code().starts_with("ITEM_ETC_HOLY_RELIC_")
        || material.reference.code() != "ITEM_MK_HIGH_ACM_RUIN_ELEMENT"
    {
        return None;
    }
    TABLES
        .get()?
        .relic
        .get(&level)
        .copied()
        .filter(|cost| *cost <= material.stack_size())
}

fn roll(
    target: Item,
    stone: &RefItemData,
    method: u8,
    items: &'static DataMap<RefItemData>,
    rng: &mut impl rand::Rng,
) -> Option<Option<Item>> {
    let t = TABLES.get()?;
    let current = target.reference;
    let id = current.common.ref_id;
    let degree = current.combat.degree();
    let grade = target.type_data.upgrade_level()?;
    if target.broken()
        || target.advanced != 0
        || !current.common.service
        || !stone.common.service
        || !matches!(current.common.type_id, TypeId(3, 1, 1..=6 | 9..=12, _))
        || stone.params[1] != 1
        || !reinforce::matches_category(
            current.common.type_id.2,
            [stone.params[2], stone.params[3], stone.extra_params[0]],
        )
    {
        return None;
    }
    let (mut next, min, plus, kind) = match (method, stone.common.type_id) {
        (20, TypeId(3, 3, 11, k @ (14 | 15 | 19 | 20))) if isize::from(degree) == stone.params[0] => {
            let &(next, min, plus) = t.awaken.get(&id)?;
            (
                next,
                min,
                plus,
                match k {
                    14 => 1,
                    15 => 2,
                    19 => 12,
                    _ => 13,
                },
            )
        },
        (23, TypeId(3, 3, 3, 21)) if stone.code().ends_with("_ARCHEMY_CLASSUP_0_0") && degree >= 12 => {
            let &(next, min) = t.rank.get(&id)?;
            (next, min, 0, 10)
        },
        _ => return None,
    };
    if grade < min {
        return None;
    }
    // A successful Magic -> Rare roll has a small local chance to skip one rank.
    if method == 23 && rng.random_range(0..100u8) == 0 {
        if let Some(&(skip, _)) = t.rank.get(&next) {
            next = skip;
        }
    }
    let reference = items.find_id(next)?;
    if !reference.common.service
        || current.common.type_id != reference.common.type_id
        || reference.combat.degree() != degree + u8::from(method == 20)
    {
        return None;
    }
    let group = if method == 23 {
        7
    } else {
        (reference.combat.item_class - 1) % 3 + 1
    };
    let odds = rate(group, kind)?;
    if rng.random_range(0..100u8) >= odds {
        return Some(None);
    }
    let mut result = target;
    result.reference = reference;
    // Keep sockets, existing blues and variance. The new reference owns the
    // resulting reinforcement and durability cap. Never refill wear here.
    result.type_data = ItemTypeData::Equipment {
        upgrade_level: plus,
        durability: target
            .type_data
            .durability()
            .map(|old| old.min(result.max_durability())),
    };
    Some(Some(result))
}

pub(super) fn prepare(draft: &mut checkout::Draft, method: u8, items: &[Input]) -> Result<Reply, u16> {
    let &[one, two] = items else { return Err(INVALID) };
    let ((target, gear), (material, stone)) = if matches!(one.1.type_data, ItemTypeData::Equipment { .. }) {
        (one, two)
    } else {
        (two, one)
    };
    if !matches!(stone.type_data, ItemTypeData::Consumable { .. }) {
        return Err(INVALID);
    }
    let outcome = roll(gear, stone.reference, method, WorldData::items(), &mut rand::rng()).ok_or(INVALID)?;
    if let Some(new) = outcome {
        draft.inventory.put_item_at(target, new).map_err(|_| INVALID)?;
    }
    draft.inventory.take_from_slot(material, 1).map_err(|_| INVALID)?;
    let result = UpgradeResult::Finished {
        costs: vec![UpgradeDebit {
            slot: material.into(),
            remaining: stone.stack_size() - 1,
        }],
        result_id: outcome.map_or(0, |item| item.reference.common.ref_id),
        target: target.into(),
        material: material.into(),
        item: outcome.as_ref().map(wire).transpose()?,
    };
    Ok(Reply::Upgrade(method, result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_upgrade_links_and_relic_prices() {
        stones::load_test_catalog();
        let items = crate::world::packed_test_items();
        let t = TABLES.get().unwrap();
        let get = |id| items.find_id(id).unwrap();
        assert_eq!(t.awaken.len(), 1974);
        assert_eq!(t.rank.len(), 752);
        assert_eq!(t.relic.len(), 15);
        for (&source, &(target, _, _)) in &t.awaken {
            assert_eq!(get(source).combat.degree() + 1, get(target).combat.degree());
            assert!(
                get(source).common.type_id == get(target).common.type_id,
                "{source} -> {target}"
            );
        }
        for (&source, &(target, _)) in &t.rank {
            assert_eq!(get(source).combat.item_class + 1, get(target).combat.item_class);
            assert!(
                get(source).common.type_id == get(target).common.type_id,
                "{source} -> {target}"
            );
        }
        let mut rng = StdRng::seed_from_u64(42);
        let gear = |id, upgrade_level| Item {
            reference: get(id),
            variance: Some(24),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3], locked: false,
            type_data: ItemTypeData::Equipment {
                upgrade_level,
                durability: Some(30),
            },
        };
        assert!(roll(gear(101, 6), get(38240), 20, items, &mut rng).is_none());
        assert!(roll(gear(101, 8), get(38241), 20, items, &mut rng).is_none());
        let upgraded = roll(gear(101, 8), get(38240), 20, items, &mut rng).unwrap().unwrap();
        assert_eq!(upgraded.reference.common.ref_id, 4047);
        assert_eq!(upgraded.upgrade_level(), 0);
        assert!(roll(gear(4049, 9), get(42499), 23, items, &mut rng).is_none());
        let mut seen = [false; 2];
        for _ in 0..50 {
            let result = roll(gear(4047, 8), get(42499), 23, items, &mut rng).unwrap();
            if let Some(item) = result {
                assert!(matches!(item.reference.common.ref_id, 4048 | 4049));
            }
            seen[usize::from(result.is_some())] = true;
        }
        assert!(seen[0] && seen[1]);
        let material = Item {
            type_data: ItemTypeData::Consumable { amount: 5 },
            ..gear(44124, 0)
        };
        assert_eq!(relic_cost(&gear(44239, 14), &material), Some(5));
        assert!(relic_cost(&gear(44239, 15), &material).is_none());
        assert!(
            reinforce::apply(gear(24385, 0), get(24397), None, 100, &mut rng)
                .unwrap()
                .success
        );
        assert!(reinforce::apply(gear(101, 0), get(24397), None, 100, &mut rng).is_none());
    }
}
