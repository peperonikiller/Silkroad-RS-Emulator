mod bonuses;
pub use bonuses::{calc_base_equip_stat, unpack_variance_5bit, EquipmentBonuses};

use crate::common::RefCommon;
use crate::{DataEntry, DataMap, FileError, ParseError};
use num_enum::TryFromPrimitive;
use pk2_sync::sync::Pk2;
use std::fmt::{Debug, Formatter};
use std::num::{NonZeroU16, NonZeroU8};
use std::str::FromStr;

pub fn load_item_map(pk2: &Pk2<impl std::io::Read + std::io::Seek>) -> Result<DataMap<RefItemData>, FileError> {
    DataMap::from(pk2, "/server_dep/silkroad/textdata/ItemData.txt")
}

#[derive(TryFromPrimitive, Copy, Clone, Eq, PartialEq, Debug)]
#[repr(u8)]
pub enum RefItemRarity {
    General = 0,
    Blue = 1,
    Seal = 2,
    Set = 3,
    Roc = 6,
    Legend = 8,
}

#[derive(TryFromPrimitive, Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RefBiologicalType {
    Female = 0,
    Male = 1,
    Both = 2,
    Pet1 = 3,
    Pet2 = 4,
    Pet3 = 5,
}

impl FromStr for RefBiologicalType {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let value: u8 = s.parse()?;
        Ok(RefBiologicalType::try_from(value)?)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ItemCombatStats {
    pub item_class: u8,          // col 61
    /// Row of refsetitemgroup.txt, 0 for items without a set.
    pub set_id: u8,              // col 62
    pub dur_l: f32,              // col 63
    pub dur_u: f32,              // col 64
    pub pd_l: f32,               // col 65
    pub pd_u: f32,               // col 66
    pub pd_inc: f32,             // col 67
    pub er_l: f32,               // col 68
    pub er_u: f32,               // col 69
    pub er_inc: f32,             // col 70
    pub par_l: f32,              // col 71
    pub par_u: f32,              // col 72
    pub par_inc: f32,            // col 73
    pub br_l: f32,               // col 74
    pub br_u: f32,               // col 75
    pub md_l: f32,               // col 76
    pub md_u: f32,               // col 77
    pub md_inc: f32,             // col 78
    pub mar_l: f32,              // col 79
    pub mar_u: f32,              // col 80
    pub mar_inc: f32,            // col 81
    pub pd_str_l: f32,           // col 82
    pub pd_str_u: f32,           // col 83
    pub md_int_l: f32,           // col 84
    pub md_int_u: f32,           // col 85
    pub p_atk_min_l: f32,        // col 95
    pub p_atk_min_u: f32,        // col 96
    pub p_atk_max_l: f32,        // col 97
    pub p_atk_max_u: f32,        // col 98
    pub p_atk_inc: f32,          // col 99
    pub m_atk_min_l: f32,        // col 100
    pub m_atk_min_u: f32,        // col 101
    pub m_atk_max_l: f32,        // col 102
    pub m_atk_max_u: f32,        // col 103
    pub m_atk_inc: f32,          // col 104
    pub pa_str_min_l: f32,       // col 105
    pub pa_str_min_u: f32,       // col 106
    pub pa_str_max_l: f32,       // col 107
    pub pa_str_max_u: f32,       // col 108
    pub ma_int_min_l: f32,       // col 109
    pub ma_int_min_u: f32,       // col 110
    pub ma_int_max_l: f32,       // col 111
    pub ma_int_max_u: f32,       // col 112
    pub hr_l: f32,               // col 113
    pub hr_u: f32,               // col 114
    pub hr_inc: f32,             // col 115
    pub chr_l: f32,              // col 116
    pub chr_u: f32,              // col 117
    pub max_sockets: u8,         // col 156
    pub max_magic_options: u8,   // col 158
    /// Avatar dresses only: an attachment can be worn with it. Column 159.
    pub allows_attachment: bool,
    /// Walking and running speed of a fellow's saddle, columns 46 and 47.
    pub ride_speed: [u16; 2],
}

impl ItemCombatStats {
    /// Item degree computed identically to SR_GameServer.exe (0x005E9578):
    /// `(ItemClass - 1) / 3 + 1` for equipment with `item_class > 0`.
    pub fn degree(&self) -> u8 {
        if self.item_class == 0 {
            1
        } else {
            (self.item_class - 1) / 3 + 1
        }
    }
}

/// Kind of the first two requirements of a scroll that names a lowest and a highest level.
const LEVEL_SPAN: &str = "1025";
/// The scrolls that take back skill or stat points name both levels as plain character levels.
const CHARACTER_LEVEL: &str = "1";
/// Kind of the second requirement of the energy of life, a lowest berserk level.
const BERSERK_LEVEL: &str = "769";
/// The same for the level of a fellow pet.
const FELLOW_LEVEL_SPAN: &str = "1026";

/// Equipment checks in 1.696 read four (kind, minimum) pairs. Character
/// level is mandatory, while a single matching combat mastery suffices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EquipmentRequirements {
    pub level: u8,
    masteries: [(u16, u8); 4],
    /// Highest level that may use a scroll, from its second requirement ("1~49Lv").
    pub up_to: Option<NonZeroU8>,
    /// Lowest berserk level, 1 to 4. Only the energy of life asks for one.
    pub berserk_level: Option<NonZeroU8>,
}

impl EquipmentRequirements {
    fn from_columns(elements: &[&str]) -> Result<Self, ParseError> {
        let mut result = Self::default();
        let pairs = elements.get(32..40).ok_or(ParseError::MissingColumn(39))?;
        for (slot, pair) in pairs.chunks_exact(2).enumerate() {
            let kind = match pair[0] {
                "" | "-1" | "0" => continue,
                id => id.parse::<u16>()?,
            };
            let level = pair[1].parse::<u8>()?;
            match kind {
                1 => result.level = result.level.max(level),
                11.. => result.masteries[slot] = (kind, level),
                _ => {} // job and guild ranks have separate rules
            }
        }
        Ok(result)
    }

    pub fn masteries(&self) -> impl Iterator<Item = (u32, u8)> + '_ {
        self.masteries
            .iter()
            .filter(|(id, _)| *id != 0)
            .map(|&(id, level)| (u32::from(id), level))
    }

    pub fn met_by(&self, level: u8, mastery: impl Fn(u32) -> u8) -> bool {
        if level < self.level {
            return false;
        }
        let mut alternatives = self.masteries().peekable();
        alternatives.peek().is_none() || alternatives.any(|(id, minimum)| mastery(id) >= minimum)
    }
}

#[derive(Clone)]
pub struct RefItemData {
    pub common: RefCommon,
    pub price: u64,
    /// NPC resale value, including zero. None for disabled sales or invalid prices.
    pub npc_sell_price: Option<u64>,
    pub repair_cost: u64,
    pub broken_repair_cost: u64,
    pub rarity: RefItemRarity,
    pub can_drop: bool,
    /// Can be left for other players. The pickup flag alone also allows bound items.
    pub public_drop: bool,
    /// Media column 16. Separate from storage, resale and pickup permissions.
    pub can_trade: bool,
    /// Personal storage permission (1.696 item column 19, high bit).
    pub can_store: bool,
    /// Gold per unit in the personal storage deposit prompt, column 30.
    pub storage_unit_price: u32,
    /// Conservative player exchange allowlist based on ordinary packed items.
    /// This is independent of the vendor price and ground drop permission.
    pub standard_exchange_flags: bool,
    pub max_stack_size: u16,
    /// Lower and upper bounds from PK2 columns 63 and 64, before magic options.
    pub durability_range: [u32; 2],
    pub range: Option<NonZeroU16>,
    /// First packed threshold used by loot selection and consumables.
    pub required_level: Option<NonZeroU8>,
    pub equip_requirements: EquipmentRequirements,
    pub biological_type: RefBiologicalType,
    pub params: [isize; 4],
    pub linked_skill: Option<String>,
    /// Param5..8 include additional equipment masks and advanced elixir grades.
    pub extra_params: [isize; 4],
    /// Param1's description names the magic option or native attribute on stones.
    pub stone_option: Option<String>,
    /// Exact socket skill references for the three rollable ranks.
    pub socket_skills: Option<Box<[String; 3]>>,
    /// Tablets and by-products name four elements alongside their amounts.
    /// For tablets only, the fifth name identifies the result item.
    pub processing: Option<Box<[String; 5]>>,
    pub combat: ItemCombatStats,
}

/// iSRO 1.696 uses the highest level reached for both storage deposits and NPC repairs.
pub const FREE_STORAGE_AND_REPAIR_THROUGH: u8 = 72;

/// Apply the NPC waiver only after finding damaged gear. The portable hammer
/// also needs the undiscounted quote to decide whether it can be used.
pub fn npc_repair_fee(highest_level: u8, base_price: u64) -> u64 {
    if highest_level <= FREE_STORAGE_AND_REPAIR_THROUGH { 0 } else { base_price }
}

/// The personal storage dialog counts a piece of equipment as one unit.
pub fn storage_deposit_fee(highest_level: u8, unit_price: u32, quantity: u16) -> u64 {
    if highest_level <= FREE_STORAGE_AND_REPAIR_THROUGH { 0 } else { u64::from(unit_price) * u64::from(quantity.max(1)) }
}

impl RefItemData {
    /// Ground loot policy. Direct shop grants and prizes bypass this path.
    pub fn allows_ground_loot(&self) -> bool {
        use silkroad_definitions::TypeId;
        // The three progression currencies are an explicit local exception.
        if matches!(self.code(), "ITEM_ETC_LEVEL_TOKEN_01" | "ITEM_ETC_LEVEL_TOKEN_02" | "ITEM_ETC_LEVEL_TOKEN_03") {
            return true;
        }
        match self.common.type_id {
            TypeId(3, 1, _, _) => self.public_drop && self.standard_exchange_flags,
            _ => self.can_trade,
        }
    }

    /// Several quest objects share the portable hammer type in Media 1.696.
    pub fn is_repair_hammer(&self) -> bool {
        self.common.type_id == silkroad_definitions::type_id::TypeId(3, 3, 13, 7)
            && matches!(self.code(), "ITEM_MALL_REPAIR_HAMMER" | "ITEM_PRE_MALL_REPAIR_HAMMER"
                | "ITEM_EVENT_REPAIR_HAMMER" | "ITEM_EVENT_REPAIR_HAMMER_SUPPORT" | "ITEM_QNO_TQ_FINDTHIEF_2_02")
    }

    /// 1.696 item builders 0075EF20, 00760820 and 00760FB0 use the low
    /// five variance bits and truncate the single-precision result.
    pub fn max_durability(&self, variance: u64) -> u32 {
        let [low, high] = self.durability_range;
        let fraction = (variance & 31) as f32 / 31.0;
        (low as f32 + high.saturating_sub(low) as f32 * fraction) as u32
    }

    /// iSRO 1.696 quotes each item separately with single-precision math.
    /// Restoring a broken item to one point incurs the extra PK2 fee.
    pub fn repair_price(&self, current: u32, variance: u64) -> u64 {
        self.repair_price_for_max(current, self.max_durability(variance))
    }

    pub fn repair_price_for_max(&self, current: u32, max: u32) -> u64 {
        // 006E2B50 excludes both jewelry families, even when carried in the bag.
        if matches!(self.common.type_id, silkroad_definitions::type_id::TypeId(3, 1, 5 | 12, _)) {
            return 0;
        }
        if max <= 1 || current >= max || self.repair_cost == 0 {
            return 0;
        }
        let missing = max - current.max(1);
        let rate = (self.repair_cost as f32 / max as f32).max(1.0);
        let base = if current == 0 { self.broken_repair_cost } else { 0 };
        base.saturating_add((missing as f32 * rate) as u64)
    }
}

/// Shared item reuse family, delay and channel duration in milliseconds.
pub fn reuse(kind: [u8; 4], params: [isize; 4], european: bool) -> (u32, u32, u32) {
    reuse_with_status(kind, params, european, 0)
}

/// Snapshot the 1.696 B04C timer at successful use. The family is the packed
/// consumable type, independent of stack, size and flat vs percentage recovery.
/// The status bits are the 3057 mask tested at 00DAAEF9 and 00DAAF45.
pub fn reuse_with_status(
    kind: [u8; 4],
    params: [isize; 4],
    european: bool,
    status: u32,
) -> (u32, u32, u32) {
    let key = u32::from_le_bytes(kind);
    match kind {
        // Timed Hwan refills share a link with the ordinary one-second items.
        [0x30, 0x0c, 1, 8] if params[0] == 5 && params[1] > 0 => {
            (key, params[1].clamp(1000, 1_200_000) as u32, 0)
        }
        [0x30, 0x0c, 1, link @ 1..=3] => {
            let base = if params[1] != 0 || params[3] != 0 {
                4000
            } else if european {
                15000
            } else {
                1000
            };
            let penalty = match link {
                1 if status & (1 << 21) != 0 => 4000, // Panic
                2 if status & (1 << 22) != 0 => 4000, // Combustion
                _ => 0, // Vigor has its own link, even under both effects.
            };
            (key, base + penalty, 0)
        }
        // Purification Pills at 00DAB311. The potions with both effects read their
        // time from the record (00DAB3AC, 00DAB3C9), which is 2000 in all of them.
        [0x30, 0x0c, 2, 1] => (key, 20_000, 0),
        [0x30, 0x0c, 2, 9] => (key, 2000, 0),
        [_, _, 3, 1 | 3] => (0xffff_0001, 1000, params[0].clamp(0, 600_000) as u32),
        _ => (key, 1000, 0),
    }
}

impl Debug for RefItemData {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefItemData")
            .field("ref_id", &self.common.ref_id)
            .field("id", &self.common.id)
            .finish()
    }
}

impl PartialEq for RefItemData {
    fn eq(&self, other: &Self) -> bool {
        self.ref_id() == other.ref_id()
    }
}

impl DataEntry for RefItemData {
    fn ref_id(&self) -> u32 {
        self.common.ref_id
    }

    fn code(&self) -> &str {
        &self.common.id
    }
}

pub fn is_honor_weapon(common: &RefCommon) -> bool {
    common.id.ends_with("_HONOR") && matches!(common.type_id, silkroad_definitions::TypeId(3, 1, 6, _))
}

impl FromStr for RefItemData {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let elements = s.split('\t').collect::<Vec<&str>>();
        let common = RefCommon::from_columns(&elements)?;
        let range: u16 = elements.get(94).ok_or(ParseError::MissingColumn(94))?.parse()?;
        let required_level: u8 = elements.get(33).ok_or(ParseError::MissingColumn(33))?.parse()?;
        let equip_requirements = if matches!(common.type_id, silkroad_definitions::type_id::TypeId(3, 1, _, _)) {
            EquipmentRequirements::from_columns(&elements)?
        } else {
            // Preserve the character-level check on ammunition.
            EquipmentRequirements {
                level: required_level,
                up_to: match (elements.get(32), elements.get(34), elements.get(35)) {
                    (Some(&CHARACTER_LEVEL), Some(&CHARACTER_LEVEL), Some(highest))
                    | (Some(&LEVEL_SPAN), Some(&LEVEL_SPAN), Some(highest))
                    | (Some(&FELLOW_LEVEL_SPAN), Some(&FELLOW_LEVEL_SPAN), Some(highest)) => NonZeroU8::new(highest.parse()?),
                    _ => None,
                },
                berserk_level: match (elements.get(34), elements.get(35)) {
                    (Some(&BERSERK_LEVEL), Some(lowest)) => NonZeroU8::new(lowest.parse()?),
                    _ => None,
                },
                ..Default::default()
            }
        };
        let rarity: u8 = elements.get(15).ok_or(ParseError::MissingColumn(15))?.parse()?;
        let can_drop = elements.get(21).ok_or(ParseError::MissingColumn(21))?.parse::<u8>()?;
        if can_drop > 1 {
            return Err(ParseError::InvalidBoolean(can_drop));
        }

        let repair_cost = elements
            .get(27)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0)
            .round() as u64;
        let col_f32 = |idx: usize| -> f32 {
            elements
                .get(idx)
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0)
        };
        let col_u8 = |idx: usize| -> u8 {
            elements
                .get(idx)
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0)
        };

        let combat = ItemCombatStats {
            item_class: col_u8(61),
            set_id: col_u8(62),
            dur_l: col_f32(63),
            dur_u: col_f32(64),
            pd_l: col_f32(65),
            pd_u: col_f32(66),
            pd_inc: col_f32(67),
            er_l: col_f32(68),
            er_u: col_f32(69),
            er_inc: col_f32(70),
            par_l: col_f32(71),
            par_u: col_f32(72),
            par_inc: col_f32(73),
            br_l: col_f32(74),
            br_u: col_f32(75),
            md_l: col_f32(76),
            md_u: col_f32(77),
            md_inc: col_f32(78),
            mar_l: col_f32(79),
            mar_u: col_f32(80),
            mar_inc: col_f32(81),
            pd_str_l: col_f32(82),
            pd_str_u: col_f32(83),
            md_int_l: col_f32(84),
            md_int_u: col_f32(85),
            p_atk_min_l: col_f32(95),
            p_atk_min_u: col_f32(96),
            p_atk_max_l: col_f32(97),
            p_atk_max_u: col_f32(98),
            p_atk_inc: col_f32(99),
            m_atk_min_l: col_f32(100),
            m_atk_min_u: col_f32(101),
            m_atk_max_l: col_f32(102),
            m_atk_max_u: col_f32(103),
            m_atk_inc: col_f32(104),
            pa_str_min_l: col_f32(105),
            pa_str_min_u: col_f32(106),
            pa_str_max_l: col_f32(107),
            pa_str_max_u: col_f32(108),
            ma_int_min_l: col_f32(109),
            ma_int_min_u: col_f32(110),
            ma_int_max_l: col_f32(111),
            ma_int_max_u: col_f32(112),
            hr_l: col_f32(113),
            hr_u: col_f32(114),
            hr_inc: col_f32(115),
            chr_l: col_f32(116),
            chr_u: col_f32(117),
            max_sockets: col_u8(156),
            max_magic_options: col_u8(158),
            allows_attachment: col_u8(159) == 1,
            // The client only rides on a saddle of the Item Mall (00742070).
            ride_speed: if common.type_id == silkroad_definitions::TypeId(3, 5, 3, 0) && elements.get(7) == Some(&"1") {
                [46, 47].map(|i| elements.get(i).and_then(|v| v.parse().ok()).unwrap_or(0))
            } else {
                [0; 2]
            },
        };

        let type_id = common.type_id;
        // First-degree Fellow gear uses different roll endpoints in the 1.706
        // tooltip. Match only the observed rows and keep the raw combat fields.
        let durability_range = match (type_id, combat.item_class, combat.dur_l, combat.dur_u) {
            (silkroad_definitions::TypeId(3, 5, 2, 0), 1, 100.0, 44.0) => [61, 74],
            (silkroad_definitions::TypeId(3, 5, 4 | 7, 0), 1, 100.0, 133.0) => [183, 224],
            (_, _, low, high) => [low as u32, high as u32],
        };
        Ok(Self {
            common,
            price: elements.get(26).ok_or(ParseError::MissingColumn(26))?.parse()?,
            // NPC sales have their own permission, independent of player exchange.
            npc_sell_price: if elements.get(17) == Some(&"1") {
                elements.get(31).and_then(|v| v.parse().ok())
            } else {
                None
            },
            repair_cost,
            broken_repair_cost: elements.get(28).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).round() as u64,
            rarity: RefItemRarity::try_from(rarity)?,
            can_drop: can_drop == 1,
            can_trade: elements.get(16) == Some(&"1"),
            public_drop: elements.get(20) == Some(&"3") && can_drop == 1,
            can_store: col_u8(19) & 0x80 != 0,
            storage_unit_price: elements.get(30).ok_or(ParseError::MissingColumn(30))?.parse()?,
            standard_exchange_flags: elements.get(7) == Some(&"0")
                && elements.get(16..20) == Some(&["1", "1", "1", "255"][..]),
            params: [
                elements.get(118).ok_or(ParseError::MissingColumn(118))?.parse()?,
                elements.get(120).ok_or(ParseError::MissingColumn(120))?.parse()?,
                elements.get(122).ok_or(ParseError::MissingColumn(122))?.parse()?,
                elements.get(124).ok_or(ParseError::MissingColumn(124))?.parse()?,
            ],
            linked_skill: elements
                .get(119)
                // Pet, riding and transport scrolls name their companion model and recipe scrolls their recipe here instead. A manual of a fortress names what it builds, a guard scroll its guard, a tablet its monster and a crest its title. Siege vehicles and guild mercenaries have their characters here too.
                .filter(|value| {
                    ["SKILL_", "P2SKILL_", "COS_P_", "COS_PET2_", "COS_C_", "CART_COS_", "MK_RC_", "STRUCTURE_", "COS_GUARD_", "MOB_FW_", "TITLE_", "MK_HIGH_ACM_TITLE_", "COS_T_FORTRESS_", "COS_GUILD_"].iter().any(|prefix| value.starts_with(prefix))
                })
                .map(|value| (*value).to_owned()),
            extra_params: [126, 128, 130, 132].map(|i| {
                elements.get(i).and_then(|v| v.parse().ok()).unwrap_or(0)
            }),
            socket_skills: (type_id == silkroad_definitions::TypeId(3, 3, 11, 8)).then(|| {
                Box::new([123,125,127].map(|i| elements.get(i).filter(|v|v.starts_with("SKILL_")).copied().unwrap_or_default().to_owned()))
            }),
            stone_option: match type_id {
                silkroad_definitions::TypeId(3, 3, 11, 1 | 2 | 7 | 13) => elements
                    .get(119)
                    .filter(|v| v.starts_with("MATTR_") || v.starts_with("NATTR_"))
                    .map(|v| (*v).to_owned()),
                _ => None,
            },
            processing: match type_id {
                // An evolution potion names the scroll of each line in the first three.
                silkroad_definitions::TypeId(3, 3, 11, 3 | 4) | silkroad_definitions::TypeId(3, 3, 16, 5) => Some(Box::new(
                    [119, 121, 123, 125, 127].map(|i| {
                        elements.get(i).filter(|v| v.starts_with("ITEM_")).copied().unwrap_or_default().to_owned()
                    }),
                )),
                // The scroll of a fellow pet names the pet first, then five pieces of gear.
                silkroad_definitions::TypeId(3, 2, 1, 3) => Some(Box::new(
                    [121, 123, 125, 127, 129].map(|i| {
                        elements.get(i).filter(|v| v.starts_with("ITEM_")).copied().unwrap_or_default().to_owned()
                    }),
                )),
                _ => None,
            },
            range: NonZeroU16::new(range),
            required_level: NonZeroU8::new(required_level),
            equip_requirements,
            biological_type: elements.get(58).ok_or(ParseError::MissingColumn(58))?.parse()?,
            max_stack_size: elements.get(57).ok_or(ParseError::MissingColumn(57))?.parse()?,
            durability_range,
            combat,
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn berserk_refill_interval_comes_from_the_consumed_variant() {
        let kind = [0x30, 0x0c, 1, 8];
        for (interval, ms) in [(-1, 1000), (180_000, 180_000), (600_000, 600_000), (1_200_000, 1_200_000)] {
            assert_eq!(
                reuse(kind, [5, interval, -1, -1], true),
                (u32::from_le_bytes(kind), ms, 0)
            );
        }
    }

    #[test]
    fn potion_timing_uses_the_consumed_item_and_only_its_link_penalty() {
        for (link, flat, grain, penalty_bit) in [
            (1, [220, 0, 0, 0], [0, 25, 0, 0], 1 << 21),
            (2, [0, 0, 820, 0], [0, 0, 0, 25], 1 << 22),
            (3, [120, 0, 120, 0], [0, 25, 0, 25], 0),
        ] {
            let kind = [0x30, 0x0c, 1, link];
            for (eu, plain_ms) in [(false, 1000), (true, 15000)] {
                for mask in [0, 1 << 21, 1 << 22, 0x0060_0000, 1 << 5] {
                    let extra = if mask & penalty_bit != 0 { 4000 } else { 0 };
                    for (item, base) in [(flat, plain_ms), (grain, 4000)] {
                        assert_eq!(
                            reuse_with_status(kind, item, eu, mask),
                            (u32::from_le_bytes(kind), base + extra, 0)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn each_kind_of_cure_has_its_own_timer_for_both_races() {
        for (kind, ms) in [(1, 20_000), (6, 1000), (7, 1000), (9, 2000)] {
            for european in [false, true] {
                let word = [0x30, 0x0c, 2, kind];
                assert_eq!(
                    reuse_with_status(word, [63, 68, 25145280, 3], european, 0x0060_0000),
                    (u32::from_le_bytes(word), ms, 0)
                );
            }
        }
    }

    const COLUMN_COUNT: usize = 125;

    fn item_row() -> Vec<String> {
        let mut elements = vec![String::from("0"); COLUMN_COUNT];
        elements[0] = String::from("1"); // service
        elements[1] = String::from("55"); // ref id
        elements[2] = String::from("ITEM_ETC_HP_POTION_01");
        elements[9] = String::from("3"); // TypeID1
        elements[10] = String::from("3"); // TypeID2
        elements[11] = String::from("1"); // TypeID3
        elements[12] = String::from("1"); // TypeID4
        elements[13] = String::from("300000"); // despawn time
        elements[14] = String::from("0"); // country
        elements[26] = String::from("150"); // price
        elements[33] = String::from("5"); // required level
        elements[57] = String::from("50"); // max stack size
        elements[58] = String::from("2"); // biological type
        elements[94] = String::from("0"); // range
        for column in [118, 120, 122, 124] {
            elements[column] = String::from("0");
        }
        elements
    }

    fn parse_row(elements: Vec<String>) -> Result<RefItemData, ParseError> {
        let joined = elements.join("\t");
        RefItemData::from_str(&joined)
    }

    #[test]
    fn first_degree_fellow_gear_uses_the_displayed_durability_for_repairs() {
        let piece = |family, slot, degree, upper| {
            let mut row = item_row();
            for (column, value) in [
                (10, family), (11, slot), (12, 0), (27, 45), (33, 1), (61, degree), (63, 100), (64, upper),
            ] {
                row[column] = value.to_string();
            }
            parse_row(row).unwrap()
        };
        for slot in [4, 7] {
            let gear = piece(5, slot, 1, 133);
            assert_eq!([0, 16, 31, 63].map(|roll| gear.max_durability(roll)), [183, 204, 224, 224]);
            assert_eq!(gear.repair_price(70, 0), 113);
            assert_eq!(gear.repair_price(183, 0), 0);
        }
        let charm = piece(5, 2, 1, 44);
        assert_eq!([0, 31].map(|roll| charm.max_durability(roll)), [61, 74]);
        // Other equipment, degrees and custom data keep their own columns.
        assert_eq!(piece(1, 4, 1, 133).durability_range, [100, 133]);
        assert_eq!(piece(5, 4, 2, 133).durability_range, [100, 133]);
        assert_eq!(piece(5, 4, 1, 160).durability_range, [100, 160]);
    }

    #[test]
    fn alchemy_preserves_grade_masks_stone_names_and_recipe_links() {
        let mut row = item_row();
        row.resize(133, "0".into());
        row[11] = "11".into();
        row[12] = "3".into();
        row[119] = "ITEM_ELEMENT_A".into();
        row[125] = "ITEM_ELEMENT_D".into();
        row[127] = "ITEM_TABLET_RESULT".into();
        let formula = parse_row(row.clone()).unwrap().processing.unwrap();
        assert_eq!(formula[0], "ITEM_ELEMENT_A");
        assert_eq!(formula[3], "ITEM_ELEMENT_D");
        assert_eq!(formula[4], "ITEM_TABLET_RESULT");
        row[12] = "1".into();
        row[119] = "MATTR_STR".into();
        let stone = parse_row(row.clone()).unwrap();
        assert_eq!(stone.stone_option.as_deref(), Some("MATTR_STR"));
        assert!(stone.processing.is_none());
        row[11] = "10".into();
        for (index, value) in [(126, "201326592"), (128, "-1"), (130, "2"), (132, "1")] {
            row[index] = value.into();
        }
        let elixir = parse_row(row).unwrap();
        assert_eq!(elixir.extra_params, [201326592, -1, 2, 1]);
        assert!(elixir.stone_option.is_none());
    }

    #[test]
    fn equip_requirements_separate_character_level_and_alternative_masteries() {
        let mut row = item_row();
        row[10] = "1".into();
        row[11] = "10".into();
        for (i, v) in ["513", "13", "1", "10", "-1", "0", "518", "12"].iter().enumerate() {
            row[32 + i] = v.to_string();
        }
        let item = parse_row(row.clone()).unwrap();
        assert_eq!(item.required_level.unwrap().get(), 13);
        let req = item.equip_requirements;
        assert_eq!(req.level, 10);
        assert_eq!(req.masteries().collect::<Vec<_>>(), [(513, 13), (518, 12)]);
        assert!(!req.met_by(9, |_| 13));
        assert!(!req.met_by(110, |id| if id == 515 { 110 } else { 11 }));
        assert!(req.met_by(12, |id| if id == 518 { 12 } else { 0 }));
        assert!(req.met_by(13, |id| if id == 513 { 13 } else { 0 }));
        row[39] = "bad".into();
        assert!(parse_row(row).is_err());
    }

    #[test]
    fn public_drop_requires_drop_and_pickup_flags() {
        for (drop, pick, allowed) in [("3", "1", true), ("3", "0", false), ("0", "1", false), ("1", "1", false)] {
            let mut row = item_row();
            row[20] = drop.into();
            row[21] = pick.into();
            assert_eq!(parse_row(row).unwrap().public_drop, allowed);
        }
    }

    #[test]
    fn ground_loot_excludes_restricted_items_except_level_tokens() {
        let mut row = item_row();
        row[19] = "128".into();
        row[21] = "1".into();
        assert!(!parse_row(row.clone()).unwrap().allows_ground_loot());
        for tier in 1..=3 {
            row[2] = format!("ITEM_ETC_LEVEL_TOKEN_{tier:02}");
            assert!(parse_row(row.clone()).unwrap().allows_ground_loot());
        }
        row[2] = "ITEM_ETC_LEVEL_TOKEN_04".into();
        assert!(!parse_row(row.clone()).unwrap().allows_ground_loot());
        row[16] = "1".into();
        assert!(parse_row(row).unwrap().allows_ground_loot());
    }

    #[test]
    fn player_exchange_requires_the_ordinary_non_cash_flag_pattern() {
        let mut row = item_row();
        for (i, value) in [(7, "0"), (16, "1"), (17, "1"), (18, "1"), (19, "255")] {
            row[i] = value.into();
        }
        assert!(parse_row(row.clone()).unwrap().standard_exchange_flags);
        for (i, value) in [(7, "1"), (16, "0"), (17, "0"), (18, "0"), (19, "128"), (19, "?")] {
            let mut restricted = row.clone();
            restricted[i] = value.into();
            assert!(!parse_row(restricted).unwrap().standard_exchange_flags);
        }
    }

    #[test]
    fn honor_weapon_vendor_value_preserves_binding() {
        let mut row = item_row();
        for (column, value) in [
            (2, "ITEM_EU_SWORD_08_A_RARE_HONOR"), (10, "1"), (11, "6"),
            (12, "7"), (16, "0"), (17, "1"), (18, "1"), (19, "0"), (31, "1080000"),
        ] {
            row[column] = value.into();
        }
        let sword = parse_row(row.clone()).unwrap();
        assert!(!sword.standard_exchange_flags);
        assert!(!sword.can_store);
        assert_eq!(sword.npc_sell_price, Some(1_080_000));
    }

    #[test]
    fn merchant_sale_value_is_independent_of_binding_and_purchase_price() {
        let mut row = item_row();
        for flags in [["1", "1"], ["0", "1"], ["1", "0"], ["0", "0"]] {
            row[16] = flags[0].into();
            row[17] = flags[1].into();
            for (value, expected) in [("0", Some(0)), ("7", Some(7)), ("?", None)] {
                row[31] = value.into();
                let item = parse_row(row.clone()).unwrap();
                assert_eq!(item.price, 150);
                assert_eq!(item.npc_sell_price, if flags[1] == "1" { expected } else { None });
            }
        }
    }

    #[test]
    fn parse_item_metadata() {
        let mut row = item_row();
        row[15] = String::from("2");
        row[21] = String::from("1");

        let item = parse_row(row).unwrap();
        assert!(item.common.service);
        assert_eq!(item.rarity, RefItemRarity::Seal);
        assert!(item.can_drop);
        assert_eq!(item.max_stack_size, 50);
    }

    #[test]
    fn npc_repair_waiver_includes_the_last_free_level() {
        assert_eq!(npc_repair_fee(72, 490), 0);
        assert_eq!(npc_repair_fee(73, 490), 490);
        assert_eq!(npc_repair_fee(110, 0), 0);
        assert_eq!(npc_repair_fee(110, u64::MAX), u64::MAX);
    }

    #[test]
    fn deposit_quotes_use_the_storage_price_and_max_level_boundary() {
        let mut row = item_row();
        row[30] = "24".into();
        let unit = parse_row(row).unwrap().storage_unit_price;
        assert_eq!(storage_deposit_fee(72, unit, 3), 0);
        assert_eq!(storage_deposit_fee(73, unit, 0), 24);
        assert_eq!(storage_deposit_fee(110, unit, 3), 72);
        assert_eq!(storage_deposit_fee(110, 0, 20), 0);
    }

    #[test]
    fn storage_uses_the_high_bit_independently_of_ground_and_exchange_flags() {
        for (flags, allowed) in [("0", false), ("127", false), ("128", true), ("223", true), ("255", true)] {
            let mut row = item_row();
            row[19] = flags.to_owned();
            row[20] = "0".to_owned();
            row[21] = "0".to_owned();
            let item = parse_row(row).unwrap();
            assert_eq!(item.can_store, allowed);
            assert!(!item.public_drop);
        }
    }

    #[test]
    fn reads_the_item_buff_skill_from_param1_description() {
        let mut row = item_row();
        row[118] = "2".to_owned();
        row[119] = "SKILL_ETC_ARCHEMY_POTION_SPEED_02_01".to_owned();

        let item = parse_row(row).unwrap();
        assert_eq!(item.params[0], 2);
        assert_eq!(item.linked_skill.as_deref(), Some("SKILL_ETC_ARCHEMY_POTION_SPEED_02_01"));
    }

    #[test]
    fn inactive_item_without_drop_support() {
        let mut row = item_row();
        row[0] = String::from("0");
        row[15] = String::from("0");
        row[21] = String::from("0");

        let item = parse_row(row).unwrap();
        assert!(!item.common.service);
        assert_eq!(item.rarity, RefItemRarity::General);
        assert!(!item.can_drop);
    }

    #[test]
    fn reject_invalid_rarity_and_flags() {
        let mut row = item_row();
        row[15] = String::from("4");
        assert!(parse_row(row.clone()).is_err());

        row[15] = String::from("0");
        row[21] = String::from("2");
        assert!(parse_row(row).is_err());
    }

    #[test]
    fn combat_stats_degree_matches_gameserver_formula() {
        let mut stats = ItemCombatStats::default();
        assert_eq!(stats.degree(), 1);
        stats.item_class = 1;
        assert_eq!(stats.degree(), 1);
        stats.item_class = 3;
        assert_eq!(stats.degree(), 1);
        stats.item_class = 4;
        assert_eq!(stats.degree(), 2);
        stats.item_class = 31;
        assert_eq!(stats.degree(), 11);
    }
}
