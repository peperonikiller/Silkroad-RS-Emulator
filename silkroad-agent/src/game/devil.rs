//! iSRO 1.696 Devil's Spirit (NASRUN). Avatar and normal bag slots have
//! separate wire namespaces, but share the transactional inventory on disk.
use super::{
    alchemy::stones::{catalog::table, BlueBonuses},
    equipment::{move_player_item, Wearer},
};
use crate::comp::{inventory::PlayerInventory, status::ActiveStatusEffects};
use crate::sync::{SynchronizationCollector, Update};
use bevy::prelude::*;
use pk2_sync::sync::Pk2;
use silkroad_data::{itemdata::RefItemData, skilldata::RefSkillData, DataMap, FileError};
use silkroad_definitions::{inventory::EquipmentSlot, TypeId};
use silkroad_game_base::{Inventory, Item, MainInventorySlot};
use silkroad_protocol::inventory::{
    InventoryOperationError as Error, InventoryOperationResponseData as Reply, ItemUseRequest, ItemUseResponse,
    RentInfo,
};
use silkroad_protocol::world::SingleBuffRemoved;
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek},
    sync::OnceLock,
};

pub(crate) mod boost;

pub(crate) const SLOT: EquipmentSlot = EquipmentSlot::Extra16;
const AVATAR: u8 = 4; // 0xAE958F: 3 + TypeID4
const SPIRIT: TypeId = TypeId(3, 1, 14, 1);
const EXTENSION: TypeId = TypeId(3, 3, 13, 16);

#[derive(Default)]
struct Ability {
    hp: u16,
    mp: u16,
    block: u16,
    skills: Vec<u32>,
}

#[derive(Default)]
struct Catalog {
    items: HashMap<(u32, u8), u32>,
    abilities: HashMap<u32, Ability>,
    skills: HashSet<u32>,
}
static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn columns<const N: usize>(line: &str) -> Option<[u32; N]> {
    let mut fields = line.split('\t');
    let mut out = [0; N];
    for v in &mut out {
        *v = fields.next()?.trim().parse().ok()?;
    }
    Some(out)
}

pub(crate) fn load(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) -> Result<(), FileError> {
    let mut catalog = Catalog::default();
    for [enabled, key, item, rank] in table(media, "refabilitybyitemoptleveldata.txt")?
        .lines()
        .filter_map(columns)
    {
        if enabled == 1
            && rank <= 255
            && items
                .find_id(item)
                .is_some_and(|item| item.common.type_id == SPIRIT && item.common.id.contains("_NASRUN"))
        {
            catalog.abilities.entry(key).or_default();
            catalog.items.insert((item, rank as u8), key);
        }
    }
    for [key, opt, value] in table(media, "refmagicoptbyitemoptleveldata.txt")?
        .lines()
        .filter_map(columns)
    {
        let Some(a) = catalog.abilities.get_mut(&key) else {
            continue;
        };
        let Ok(value) = u16::try_from(value) else { continue };
        match opt {
            354 => a.hp = value,
            355 => a.mp = value,
            356 => a.block = value,
            _ => {},
        }
    }
    for [key, skill] in table(media, "refskillbyitemoptleveldata.txt")?
        .lines()
        .filter_map(columns)
    {
        let Some(a) = catalog.abilities.get_mut(&key) else {
            continue;
        };
        a.skills.push(skill);
        catalog.skills.insert(skill);
    }
    let _ = CATALOG.set(catalog);
    Ok(())
}

pub(crate) fn is_spirit(item: &Item) -> bool {
    item.reference.common.type_id == SPIRIT && item.reference.common.id.contains("_NASRUN")
}

pub(super) fn handles(kind: TypeId) -> bool {
    matches!(kind, SPIRIT | EXTENSION)
}

pub(crate) fn avatar_slot(slot: MainInventorySlot, item: &Item) -> Option<u8> {
    (slot == MainInventorySlot::Equipment(SLOT) && is_spirit(item)).then_some(AVATAR)
}

// NASRUN has no rolled white attributes. Like stone assimilation, its typed
// metadata travels with the item through inventory, alchemy and chest saves.
// Tag the expiry so legacy variance values cannot awaken an unused item.
const TAG: u64 = 0x4e53_0000_0000_0000;
fn now() -> u64 {
    chrono::Utc::now().timestamp().max(0) as u64
}
fn expiry(item: &Item) -> Option<u64> {
    let value = item.variance?;
    (is_spirit(item) && value >> 32 == TAG >> 32).then_some(value & u64::from(u32::MAX))
}
pub(crate) fn wire_variance(item: &Item) -> u64 {
    if expiry(item).is_some() {
        0
    } else {
        item.variance.unwrap_or_default()
    }
}
fn rent_at(item: &Item, time: u64) -> RentInfo {
    match expiry(item) {
        None => RentInfo::Empty,
        Some(end) => RentInfo::second(0, 1, end.saturating_sub(time) as u32),
    }
}
pub(crate) fn rent(item: &Item) -> RentInfo {
    rent_at(item, now())
}

fn ability(item: &Item) -> Option<&'static Ability> {
    if !is_spirit(item) {
        return None;
    }
    let data = CATALOG.get()?;
    let key = data.items.get(&(item.reference.common.ref_id, boost::level(item)))?;
    data.abilities.get(key)
}
pub(crate) fn active(item: &Item) -> bool {
    expiry(item).is_some_and(|end| end > now()) && ability(item).is_some()
}
pub(super) fn add_bonuses(item: &Item, stats: &mut BlueBonuses) -> bool {
    let Some(a) = ability(item).filter(|_| active(item)) else {
        return false;
    };
    stats.spirit_hp_pct = a.hp;
    stats.spirit_mp_pct = a.mp;
    stats.block = stats.block.saturating_add(a.block);
    true
}
pub(super) fn spirit_skill(skill: &RefSkillData) -> bool {
    skill.id.contains("_NASRUN_")
}
pub(super) fn grants(bag: &Inventory, id: u32) -> bool {
    bag.get_equipment_item(SLOT)
        .filter(|item| active(item))
        .and_then(ability)
        .is_some_and(|a| a.skills.contains(&id))
}

fn bag_slot(bag: &Inventory, raw: u8) -> Option<MainInventorySlot> {
    let slot = bag.slot_from_raw(raw).ok()?;
    matches!(slot, MainInventorySlot::Bag(_)).then_some(slot)
}

pub(super) fn use_item(inv: &mut Inventory, request: &ItemUseRequest, level: u8, time: u64) -> Option<ItemUseResponse> {
    let raw = request.slot & 0x7f;
    let slot = bag_slot(inv, raw)?;
    let used = *inv.get_item_at(slot)?;
    let def = used.reference;
    if request.kind() != def.common.type_id.to_packed_le_bytes()
        || !def.common.service
        || def.required_level.is_some_and(|l| l.get() > level)
    {
        return None;
    }
    let duration = u32::try_from(def.params[0]).ok()?;
    if duration == 0 {
        return None;
    }
    let (target, base) = match (def.common.type_id, request.extra.as_slice()) {
        (SPIRIT, []) if expiry(&used).is_none() && is_spirit(&used) => (slot, time),
        (EXTENSION, [raw_target]) if def.common.id.contains("_NASRUN_EXTENSION") => {
            let target = bag_slot(inv, *raw_target)?;
            (target, expiry(inv.get_item_at(target)?)?.max(time))
        },
        _ => return None,
    };
    let mut gear = *inv.get_item_at(target)?;
    ability(&gear)?;
    let end = u32::try_from(base.checked_add(duration.into())?).ok()?;
    gear.variance = Some(TAG | u64::from(end));
    if target != slot {
        inv.take_from_slot(slot, 1).ok()?;
    }
    inv.put_item_at(target, gear).ok()?;
    Some(ItemUseResponse::Success {
        slot: raw,
        remaining_amount: inv.get_item_at(slot).map_or(0, Item::stack_size),
        type_id: request.type_id,
    })
}

pub(super) fn move_avatar(
    inv: &mut Inventory,
    wearer: Wearer,
    bag: u8,
    avatar: u8,
    equip: bool,
) -> Result<Reply, Error> {
    let cell = bag_slot(inv, bag).ok_or(Error::InvalidTarget)?;
    let worn = MainInventorySlot::Equipment(SLOT);
    let (source, target) = if equip { (cell, worn) } else { (worn, cell) };
    if avatar != AVATAR
        || !inv.get_item_at(source).is_some_and(is_spirit)
        || inv.get_item_at(target).is_some_and(|i| !is_spirit(i))
    {
        return Err(Error::EquipItemErr);
    }
    let amount = move_player_item(inv, wearer, source, target, 1)?;
    Ok(if equip {
        Reply::EquipAvatar {
            bag,
            avatar,
            amount,
            additional: vec![],
        }
    } else {
        Reply::UnequipAvatar {
            avatar,
            bag,
            amount,
            additional: vec![],
        }
    })
}

// Expiry need not mutate a slot (or require space in the bag). Invalidate
// cached passives once, and remove borrowed effects on expiry or gear swaps.
pub(super) fn expire(
    collector: Res<SynchronizationCollector>,
    mut players: Query<(Entity, &mut PlayerInventory, &mut ActiveStatusEffects)>,
) {
    let Some(data) = CATALOG.get() else { return };
    for (entity, mut inv, mut status) in &mut players {
        // Also when the extra levels of a scroll run out.
        let spirit = inv.get_equipment_item(SLOT).filter(|item| active(item)).and_then(ability);
        if status.equipment.spirit_hp_pct != 0
            && spirit.map(|a| (a.hp, a.mp)) != Some((status.equipment.spirit_hp_pct, status.equipment.spirit_mp_pct))
        {
            inv.set_changed();
        }
        if status
            .buffs
            .iter()
            .any(|b| data.skills.contains(&b.skill_id) && !grants(&inv, b.skill_id))
        {
            status.buffs.retain(|b| {
                if !data.skills.contains(&b.skill_id) || grants(&inv, b.skill_id) {
                    return true;
                }
                collector.send_update(Update::update_all(
                    entity,
                    SingleBuffRemoved {
                        count: 1,
                        token: b.token,
                    },
                ));
                false
            });
        }
    }
}

// msid is the percentage of monster defence ignored. Never applied to PvP.
pub(crate) fn monster_defense(status: Option<&ActiveStatusEffects>, defense: f32) -> f32 {
    let Some(status) = status else { return defense };
    let Some(data) = CATALOG.get() else { return defense };
    let pct = status
        .buffs
        .iter()
        .filter(|buff| data.skills.contains(&buff.skill_id))
        .filter_map(|buff| crate::world::WorldData::skills().find_id(buff.skill_id))
        .filter_map(ignore_percent)
        .max()
        .unwrap_or_default();
    defense * (1. - pct.min(100) as f32 / 100.)
}
fn ignore_percent(skill: &RefSkillData) -> Option<u32> {
    skill.params.iter().find_map(|p| match p {
        silkroad_data::skilldata::SkillParam::Extension { tag, values } if tag == "msid" => values.first().copied(),
        _ => None,
    })
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::world::{packed_test_items, packed_test_skills};
    use silkroad_game_base::{ChangeTracked, ItemTypeData, Race};

    pub(in crate::game) fn setup() -> Inventory {
        let archive = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        load(&archive, packed_test_items()).unwrap();
        let mut inv = Inventory::new(32);
        for (raw, id, type_data) in [
            (
                17,
                24391,
                ItemTypeData::Equipment {
                    upgrade_level: 0,
                    durability: None,
                },
            ),
            (18, 24395, ItemTypeData::Consumable { amount: 1 }),
        ] {
            let item = Item {
                reference: packed_test_items().find_id(id).unwrap(),
                type_data,
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                variance: None,
            };
            inv.set_item(inv.slot_from_raw(raw).unwrap(), item).unwrap();
        }
        inv
    }
    #[test]
    #[ignore = "requires local 1.696 Media.pk2"]
    fn devil_awakening_and_extension() {
        // The low four bits are flags of the item.
        let flagged = |kind: TypeId| {
            let [first, a, b, c] = kind.to_packed_le_bytes();
            [first | 1, a, b, c]
        };
        let mut inv = setup();
        let wearer = Wearer::from_model(110, Race::Chinese, "CHAR_CH_MAN_TEST", None);
        let awake = ItemUseRequest {
            slot: 17,
            type_id: flagged(SPIRIT),
            extra: vec![],
        };
        let mut extend = ItemUseRequest {
            slot: 18,
            type_id: flagged(EXTENSION),
            extra: vec![17],
        };
        let time = now();
        assert!(move_avatar(&mut inv, wearer, 17, 4, true).is_err());
        assert!(use_item(&mut inv, &extend, 110, time).is_none());
        assert!(inv.changes().is_empty());
        assert!(matches!(
            use_item(&mut inv, &awake, 110, time),
            Some(ItemUseResponse::Success {
                remaining_amount: 1,
                ..
            })
        ));
        assert!(use_item(&mut inv, &awake, 110, time).is_none());
        assert!(move_avatar(&mut inv, wearer, 17, 3, true).is_err());
        let female = Wearer::from_model(110, Race::Chinese, "CHAR_CH_WOMAN_TEST", None);
        assert!(move_avatar(&mut inv, female, 17, 4, true).is_err());
        assert!(move_avatar(&mut inv, wearer, 17, 4, true).is_ok());
        assert!(grants(&inv, 31146));
        assert!(!grants(&inv, 31149));
        let item = inv.get_equipment_item(SLOT).unwrap();
        assert_eq!(wire_variance(item), 0);
        assert!(matches!(
            rent_at(item, time),
            RentInfo::Second {
                meter_rate: 2419200,
                ..
            }
        ));
        assert!(matches!(
            rent_at(item, time + 2419201),
            RentInfo::Second { meter_rate: 0, .. }
        ));
        extend.extra = vec![16];
        assert!(use_item(&mut inv, &extend, 110, time).is_none());
        assert!(move_avatar(&mut inv, wearer, 17, 4, false).is_ok());
        assert!(!grants(&inv, 31146));
        extend.extra = vec![17];
        let mut expired = inv.preview();
        assert!(use_item(&mut expired, &extend, 110, time + 3000000).is_some());
        let cell = inv.slot_from_raw(17).unwrap();
        assert_eq!(
            expiry(expired.get_item_at(cell).unwrap()),
            Some(time + 3000000 + 2419200)
        );
        assert!(matches!(
            use_item(&mut inv, &extend, 110, time + 50),
            Some(ItemUseResponse::Success {
                remaining_amount: 0,
                ..
            })
        ));
        assert_eq!(expiry(inv.get_item_at(cell).unwrap()), Some(time + 4838400));
        assert!(use_item(&mut inv, &extend, 110, time + 51).is_none());
    }
    #[test]
    #[ignore = "requires local 1.696 Media.pk2"]
    fn devil_bonuses_and_native_skills() {
        let inv = setup();
        let mut item = *inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap();
        item.variance = Some(TAG | (now() + 60));
        for (level, boost, block, skill, damage, speed) in [
            (0, 20, 1, 31146, 20., 10.),
            (3, 23, 2, 31147, 25., 15.),
            (6, 26, 3, 31148, 30., 20.),
        ] {
            item.type_data = ItemTypeData::Equipment {
                upgrade_level: level,
                durability: None,
            };
            let mut bonuses = BlueBonuses::default();
            assert!(add_bonuses(&item, &mut bonuses));
            assert_eq!(
                (bonuses.spirit_hp_pct, bonuses.spirit_mp_pct, bonuses.block),
                (boost, boost, block)
            );
            assert!(ability(&item).unwrap().skills.contains(&skill));
            let skill = packed_test_skills().find_id(skill).unwrap();
            assert!(spirit_skill(skill));
            assert_eq!(skill.timings.cooldown, 1800000);
            assert!(crate::game::status::is_buff_or_imbue_skill(skill));
            let buff = crate::game::status::build_skill_buff(skill, 12, 100, 100);
            assert_eq!(buff.remaining_ms, 600000);
            assert_eq!(
                (buff.mods.phy_atk_pct, buff.mods.mag_atk_pct, buff.mods.speed_pct),
                (damage, damage, speed)
            );
        }
        for (id, pct) in [(31149, 1), (31150, 2)] {
            let skill = packed_test_skills().find_id(id).unwrap();
            assert_eq!(ignore_percent(skill), Some(pct));
            assert_eq!(skill.timings.cooldown, 1200000);
        }
    }
}
