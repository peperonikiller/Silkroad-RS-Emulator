//! Server-side stone rolls. A missing result rejects the request without any
//! charge. A failed roll is a valid attempt and consumes its ingredients.
pub(in crate::game) mod catalog;
mod special;
mod stats;
#[cfg(test)]
mod tests;

use catalog::Catalog;
use pk2_sync::sync::Pk2;
use rand::RngExt;
use silkroad_data::{itemdata::RefItemData, FileError};
use silkroad_definitions::TypeId;
use silkroad_game_base::{
    pack_variance_5bit, resolve_attr_stone_assimilation, AssimilationOutcome, ReinforceFailureOutcome,
    ReinforceProtection,
};
pub(crate) use stats::{bonuses, BlueBonuses};
use std::sync::OnceLock;

const IMMORTAL: &str = "MATTR_ATHANASIA";
const STEADY: &str = "MATTR_SOLID";
const LUCKY: &str = "MATTR_LUCK";
const ASTRAL: &str = "MATTR_ASTRAL";
const APE: &str = "MATTR_APE";
const MAX_MAGIC: usize = 11;

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub(crate) fn load(media: &Pk2<impl std::io::Read + std::io::Seek>) -> Result<(), FileError> {
    if CATALOG.get().is_none() {
        super::upgrade::load(media)?;
        let _ = CATALOG.set(Catalog::load(media)?);
    }
    silkroad_game_base::register_durability_adjuster(stats::adjust_durability);
    Ok(())
}

#[cfg(test)]
pub(crate) fn load_test_catalog() {
    let archive =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
            .unwrap();
    load(&archive).unwrap();
}

/// The magic options that stay when `old` becomes `new`. An option goes only if
/// the old kind may have it and the new kind may not.
pub(in crate::game) fn carried_options(magic: &[u64], old: &RefItemData, new: &RefItemData) -> Vec<u64> {
    let table = CATALOG.get();
    let fits = |entry: u64| {
        table.is_none_or(|table| {
            table.resolve(entry).is_none_or(|option| table.allowed(new, option) || !table.allowed(old, option))
        })
    };
    magic.iter().copied().filter(|&entry| fits(entry)).collect()
}

/// Magic POP BIIV entries name a pair of STR and INT options.
pub(in crate::game) fn pop_options(degree: u8, value: u32) -> Option<[u64; 2]> {
    let table = CATALOG.get()?;
    // strv/intv are the avatar rows, including +5 on degree-one flags.
    // Ordinary degree-one equipment would cap these at three.
    let (strength, intelligence, grade) = match value {
        2 => ("MATTR_STR_AVATAR", "MATTR_INT_AVATAR", 1),
        5 => ("MATTR_STR_AVATAR", "MATTR_INT_AVATAR", 5),
        3 => ("MATTR_STR", "MATTR_INT", degree),
        _ => return None,
    };
    let option = |code| table.option(code, grade).map(|entry| pack(entry.id, value));
    Some([option(strength)?, option(intelligence)?])
}

pub(crate) fn one_gold_resale(item: &silkroad_game_base::Item) -> bool {
    let Some(catalog) = CATALOG.get() else { return false };
    let magic = item.magic_options();
    // In 1.696 a stored Honor repair value of 1 displays zero remaining.
    // An absent option returns 0 here and keeps the normal vendor price.
    catalog.index_of(magic, "MATTR_NOT_REPARABLE").is_some()
        || (honor_weapon(item) && catalog.value(magic, "MATTR_REPAIR") == 1)
}

/// Honor weapons use MATTR_REPAIR charges. Ordinary equipment never needs one.
pub(crate) fn honor_weapon(item: &silkroad_game_base::Item) -> bool {
    silkroad_data::itemdata::is_honor_weapon(&item.reference.common)
}

/// The stored MATTR_REPAIR value of a new honor weapon. 1.696 shows five repairs
/// in the honor shop and on the weapon right after the purchase, and it stores
/// one more than it shows.
const NEW_HONOR_WEAPON: u64 = 6;

pub(crate) fn limit_repairs(item: &mut silkroad_game_base::Item) {
    if !honor_weapon(item) {
        return;
    }
    let degree = item.reference.combat.degree();
    if let Some(option) = CATALOG.get().and_then(|catalog| new_repair_option(catalog, degree)) {
        item.magic[0] = option;
    }
}

fn new_repair_option(catalog: &Catalog, degree: u8) -> Option<u64> {
    let option = catalog.option("MATTR_REPAIR", degree)?;
    Some(u64::from(option.id) | NEW_HONOR_WEAPON << 32)
}

pub(crate) fn spend_honor_repair(item: &mut silkroad_game_base::Item) -> bool {
    let Some(catalog) = CATALOG.get() else { return false };
    // In 1.696 an absent limit allows an ordinary repair. A present
    // MATTR_REPAIR stores one more than the number shown in the tooltip.
    let Some(index) = catalog.index_of(item.magic_options(), "MATTR_REPAIR") else {
        return true;
    };
    if item.magic[index] >> 32 <= 1 {
        return false;
    }
    // Keep the entry at one so an exhausted weapon stays exhausted.
    item.magic[index] -= 1u64 << 32;
    true
}

pub(crate) fn protection(magic: &[u64]) -> ReinforceProtection {
    let Some(catalog) = CATALOG.get() else {
        return ReinforceProtection::default();
    };
    ReinforceProtection {
        has_immortal: catalog.value(magic, IMMORTAL) > 0,
        has_steady: catalog.value(magic, STEADY) > 0,
        has_astral: catalog.value(magic, ASTRAL) > 0,
        has_lucky: catalog.value(magic, LUCKY) > 0,
    }
}

pub(crate) fn consume_protection(magic: &mut Vec<u64>, failure: Option<&ReinforceFailureOutcome>, lucky: bool) {
    let Some(catalog) = CATALOG.get() else { return };
    if lucky {
        catalog.spend(magic, LUCKY);
    }
    if let Some(outcome) = failure {
        for (code, spend) in [
            (IMMORTAL, outcome.consumed_immortal),
            (STEADY, outcome.consumed_steady),
            (ASTRAL, outcome.consumed_astral),
        ] {
            if spend {
                catalog.spend(magic, code);
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Outcome {
    pub success: bool,
    pub variance: u64,
    pub magic: Vec<u64>,
    pub changed: Option<super::StoneChange>,
}

// Order follows RefItemData::bonuses and the 1.696 equipment display.
// The durability field cannot be targeted by a regular attribute stone.
fn attributes(target: &RefItemData) -> Option<&'static [&'static str]> {
    match target.common.type_id {
        TypeId(3, 1, 6, 2..=15) => Some(&[
            "",
            "NATTR_PASTR",
            "NATTR_MAINT",
            "NATTR_HR",
            "NATTR_PA",
            "NATTR_MA",
            "NATTR_CRITICAL",
        ]),
        TypeId(3, 1, 4, 1..=2) => Some(&["", "NATTR_PDSTR", "NATTR_MDINT", "NATTR_BR", "NATTR_PD", "NATTR_MD"]),
        TypeId(3, 1, 1..=3 | 9..=11, 1..=6) => {
            Some(&["", "NATTR_PDSTR", "NATTR_MDINT", "NATTR_PD", "NATTR_MD", "NATTR_ER"])
        },
        TypeId(3, 1, 5 | 12, 1..=3) => Some(&["NATTR_PAR", "NATTR_MAR"]),
        _ => None,
    }
}

fn rollable(target: &RefItemData, code: &str) -> bool {
    let c = &target.combat;
    match code {
        "" => c.dur_u > c.dur_l,
        "NATTR_PA" => c.p_atk_min_u > c.p_atk_min_l || c.p_atk_max_u > c.p_atk_max_l,
        "NATTR_MA" => c.m_atk_min_u > c.m_atk_min_l || c.m_atk_max_u > c.m_atk_max_l,
        "NATTR_PASTR" => c.pa_str_min_u > c.pa_str_min_l || c.pa_str_max_u > c.pa_str_max_l,
        "NATTR_MAINT" => c.ma_int_min_u > c.ma_int_min_l || c.ma_int_max_u > c.ma_int_max_l,
        "NATTR_HR" => c.hr_u > c.hr_l,
        "NATTR_CRITICAL" => c.chr_u > c.chr_l,
        "NATTR_PDSTR" => c.pd_str_u > c.pd_str_l,
        "NATTR_MDINT" => c.md_int_u > c.md_int_l,
        "NATTR_PD" => c.pd_u > c.pd_l,
        "NATTR_MD" => c.md_u > c.md_l,
        "NATTR_ER" => c.er_u > c.er_l,
        "NATTR_BR" => c.br_u > c.br_l,
        "NATTR_PAR" => c.par_u > c.par_l,
        "NATTR_MAR" => c.mar_u > c.mar_l,
        _ => false,
    }
}

/// Roll once before spawning monster loot, keeping the table's upgrade.
/// Use the same five-bit field order and valid ranges as attribute stones.
pub(crate) fn roll_drop_stats(item: &mut silkroad_game_base::Item, rng: &mut impl rand::Rng) {
    let target = item.reference;
    let Some(fields) = attributes(target) else { return };
    let mut variance = 0;
    for (index, field) in fields.iter().enumerate() {
        if rollable(target, field) {
            variance = pack_variance_5bit(variance, index as u8, rng.random_range(0..32));
        }
    }
    item.variance = Some(variance);
    if let Some(catalog) = CATALOG.get() {
        roll_drop_blues(catalog, target, &mut item.magic, rng);
    }
}

fn roll_drop_blues(catalog: &Catalog, target: &RefItemData, magic: &mut [u64; MAX_MAGIC], rng: &mut impl rand::Rng) {
    use rand::seq::SliceRandom;
    // Local tuning. Exclude charges, penalties and special stone-only options.
    let count = match rng.random_range(0..100) {
        0..=4 => 2,
        5..=24 => 1,
        _ => return,
    };
    let mut codes = ["MATTR_STR", "MATTR_INT", "MATTR_HP", "MATTR_MP", "MATTR_HR", "MATTR_ER"];
    codes.shuffle(rng);
    let eligible = codes
        .iter()
        .filter_map(|code| catalog.option(code, target.combat.degree()))
        .filter(|option| catalog.allowed(target, option));
    for (slot, option) in magic.iter_mut().take(count).zip(eligible) {
        *slot = pack(option.id, option.roll(rng));
    }
}

fn pack(id: u32, value: u32) -> u64 {
    u64::from(id) | (u64::from(value) << 32)
}

/// The caller supplies the server-owned assimilation percentage, never a
/// client-chosen percentage. Apply changes to a copy until costs can commit.
pub(crate) fn apply_with_catalyst(
    target: &RefItemData,
    variance: u64,
    magic: &[u64],
    stone: &RefItemData,
    assimilation: u8,
    catalyst: Option<&RefItemData>,
    rng: &mut impl rand::Rng,
) -> Option<Outcome> {
    let catalog = CATALOG.get()?;
    catalog.apply(target, variance, magic, stone, assimilation, catalyst, rng)
}

impl Catalog {
    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        target: &RefItemData,
        variance: u64,
        magic: &[u64],
        stone: &RefItemData,
        assimilation: u8,
        catalyst: Option<&RefItemData>,
        rng: &mut impl rand::Rng,
    ) -> Option<Outcome> {
        if !target.common.service
            || !stone.common.service
            || target.combat.item_class == 0
            || magic.len() > MAX_MAGIC
            || magic.iter().any(|&m| m as u32 == 0 || m >> 32 == 0)
            || assimilation > 100
        {
            return None;
        }
        if matches!(stone.common.type_id, TypeId(3, 3, 11, 13 | 18)) {
            if catalyst.is_some() || assimilation != 0 {
                return None;
            }
            return self.special(target, variance, magic, stone, rng);
        }
        let degree = target.combat.degree();
        let TypeId(3, 3, 11, kind @ (1 | 2 | 7)) = stone.common.type_id else {
            return None;
        };
        let name = stone.stone_option.as_deref()?;
        if stone.params[0] != isize::from(degree) || name.is_empty() {
            return None;
        }
        let chance = if let Some(catalyst) = catalyst {
            // The Alchemy Catalyst tooltip explicitly covers both ordinary
            // magic stones and attribute stones. It cannot boost protection.
            if !catalyst.common.service
                || kind == 7
                || catalyst.common.type_id != TypeId(3, 3, 11, 17)
                || ![0, isize::from(degree)].contains(&catalyst.params[0])
                || catalyst.params[1] != 100
            {
                return None;
            }
            100
        } else {
            u8::try_from(stone.params[3]).ok().filter(|p| (1..=100).contains(p))?
        };
        let mut result = Outcome {
            success: false,
            variance,
            magic: magic.to_vec(),
            changed: None,
        };
        let mut target_attr = None;
        let mut target_blue = None;
        if kind == 2 {
            let attr = attributes(target)?.iter().position(|&s| s == name)? as u8;
            if !rollable(target, name) {
                return None;
            }
            target_attr = Some(attr);
            if rng.random_range(0u8..100) >= chance {
                return Some(result);
            }
            result.variance = pack_variance_5bit(variance, attr, rng.random_range(0..32));
            let quality = |bits| {
                let roll = silkroad_data::itemdata::unpack_variance_5bit(bits, attr);
                (u32::from(roll) * 100 + 15) / 31
            };
            result.changed = Some(super::StoneChange {
                option_code: name.into(),
                before: quality(variance),
                after: quality(result.variance),
            });
        } else {
            let option = self.option(name, degree)?;
            if !self.allowed(target, option) {
                return None;
            }
            let existing = self.index_of(magic, name);
            if existing.is_none() && magic.len() == MAX_MAGIC {
                return None;
            }
            let value = if option.charge() {
                let charges = self.value(magic, name);
                if kind != 7 || charges >= 6 || (name == ASTRAL && charges >= self.value(magic, IMMORTAL)) {
                    return None;
                }
                charges + 1
            } else {
                option.roll(rng)
            };
            if rng.random_range(0u8..100) >= chance {
                return Some(result);
            }
            let entry = pack(option.id, value);
            // Capture the requested blue, even when its value stays the same.
            // Assimilation may also reroll a different slot below.
            if !option.code.is_ascii() || option.code.len() > 127 {
                return None;
            }
            result.changed = Some(super::StoneChange {
                option_code: option.code.clone(),
                before: existing.map_or(0, |i| (magic[i] >> 32) as u32),
                after: value,
            });
            target_blue = Some(existing.unwrap_or(magic.len()));
            if let Some(index) = existing {
                result.magic[index] = entry;
            } else {
                result.magic.push(entry);
            }
        }
        result.success = true;
        if kind != 7 && assimilation > 0 && rng.random_range(0u8..100) < assimilation {
            self.assimilate(&mut result, target, target_attr, target_blue, rng);
        }
        Some(result)
    }

    fn assimilate(
        &self,
        result: &mut Outcome,
        target: &RefItemData,
        target_attr: Option<u8>,
        target_blue: Option<usize>,
        rng: &mut impl rand::Rng,
    ) {
        let Some(fields) = attributes(target) else { return };
        // Do not reroll the designated option, protection charges, unusable
        // stats, or an option we do not understand.
        let white: Vec<_> = fields
            .iter()
            .enumerate()
            .filter(|(i, name)| Some(*i as u8) != target_attr && rollable(target, name))
            .map(|(i, _)| i as u8)
            .collect();
        let blue: Vec<_> = result
            .magic
            .iter()
            .enumerate()
            .filter_map(|(i, &entry)| {
                let d = self.resolve(entry)?;
                (Some(i) != target_blue && !d.charge() && self.allowed(target, d)).then_some((i, d))
            })
            .collect();
        let count = white.len() + blue.len();
        if count == 0 {
            return;
        }
        match resolve_attr_stone_assimilation(
            self.value(&result.magic, APE) > 0,
            u8::MAX,
            white.len() as u8,
            blue.len() as u8,
            rng.random_range(0..count as u32),
        ) {
            AssimilationOutcome::ProtectedByApe => self.spend(&mut result.magic, APE),
            AssimilationOutcome::CorruptAttrSlot(i) => {
                result.variance = pack_variance_5bit(result.variance, white[i as usize], rng.random_range(0..32));
            },
            AssimilationOutcome::CorruptMagicSlot(i) => {
                let (slot, option) = blue[i as usize];
                result.magic[slot] = pack(option.id, option.roll(rng));
            },
            AssimilationOutcome::None => {},
        }
    }
}
