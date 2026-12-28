use super::{Catalog, CATALOG};
use silkroad_game_base::{BadStatusType, Stats};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BlueBonuses {
    pub strength: u16,
    pub intelligence: u16,
    pub spirit_hp_pct: u16,
    pub spirit_mp_pct: u16,
    pub hp: u16,
    pub mp: u16,
    pub hit: u16,
    pub parry: u16,
    pub critical: u16,
    pub block: u16,
    pub evade_critical: u16,
    pub evade_block: u16,
    pub unique_damage_pct: u16,
    /// Avatar options. HR and ER raise the final rate, unlike the options of a
    /// weapon or armor, which only raise the rate of that one item.
    pub hit_pct: u16,
    pub parry_pct: u16,
    pub damage_pct: u16,
    pub absorb_pct: u16,
    pub ignore_defense_pct: u16,
    /// Percent on top of the passive recovery, see `natural_recovery`.
    pub hp_recovery_pct: u16,
    pub mp_recovery_pct: u16,
    pub repair_invalid: bool,
    durability_pct: u16,
    loss_pct: u16,
    resist: [u16; 25],
}

impl BlueBonuses {
    pub(crate) fn stats(&self, base: Stats) -> Stats {
        Stats::new(
            base.strength().saturating_add(self.strength),
            base.intelligence().saturating_add(self.intelligence),
        )
    }

    pub(crate) fn limits(&self, base: Stats, level: u8) -> (u32, u32) {
        let effective = self.stats(base);
        let boost = |v: u32, percent: u16| v.saturating_add(v.saturating_mul(percent.into()) / 100);
        (
            boost(effective.max_health(level).saturating_add(u32::from(self.hp)), self.spirit_hp_pct),
            boost(effective.max_mana(level).saturating_add(u32::from(self.mp)), self.spirit_mp_pct),
        )
    }

    pub(crate) fn duration(&self, kind: BadStatusType, duration_ms: u32) -> u32 {
        let reduction = self.resist[kind as usize].min(100);
        (u64::from(duration_ms) * u64::from(100 - reduction) / 100) as u32
    }

    /// Every bad status that a single MATTR_RESIST option can cover.
    pub(crate) fn resist_all(&mut self, value: u16) {
        use BadStatusType::*;
        for kind in [
            Freezing, Frostbite, Burn, ElectricShock, Poison, Zombie, Combustion, Stun, Disease, Sleep, Fear,
        ] {
            let resist = &mut self.resist[kind as usize];
            *resist = resist.saturating_add(value);
        }
    }

    pub(crate) fn absorb(&mut self, magic: &[u64]) {
        if let Some(catalog) = CATALOG.get() {
            self.add_with(catalog, magic);
        }
    }

    pub(super) fn add_with(&mut self, catalog: &Catalog, magic: &[u64]) {
        use BadStatusType::*;
        for &entry in magic {
            let Some(def) = catalog.resolve(entry) else { continue };
            if def.code == "MATTR_NOT_REPARABLE" {
                // This is a flag. The 1.696 tooltip gives a fixed +400%, once per item.
                self.repair_invalid = true;
                continue;
            }
            let Ok(value) = u16::try_from(entry >> 32) else {
                continue;
            };
            if def.code == "MATTR_DEC_MAXDUR" {
                self.loss_pct = self.loss_pct.saturating_add(value.min(50));
                continue;
            }
            // Keep the data-defined maximum even for imported character rows.
            if value > def.values.iter().copied().max().unwrap_or(0) {
                continue;
            }
            let field = match def.code.as_str() {
                "MATTR_AVATAR_STR" | "MATTR_AVATAR_STR_2" | "MATTR_AVATAR_STR_3" | "MATTR_AVATAR_STR_4"
                | "MATTR_STR_AVATAR" => &mut self.strength,
                "MATTR_AVATAR_INT" | "MATTR_AVATAR_INT_2" | "MATTR_AVATAR_INT_3" | "MATTR_AVATAR_INT_4"
                | "MATTR_INT_AVATAR" => &mut self.intelligence,
                "MATTR_AVATAR_HP" => &mut self.hp,
                "MATTR_AVATAR_MP" => &mut self.mp,
                "MATTR_AVATAR_HR" => &mut self.hit_pct,
                "MATTR_AVATAR_ER" => &mut self.parry_pct,
                "MATTR_AVATAR_DRUA" => &mut self.damage_pct,
                "MATTR_AVATAR_DARA" => &mut self.absorb_pct,
                "MATTR_AVATAR_HPRG" => &mut self.hp_recovery_pct,
                "MATTR_AVATAR_MPRG" => &mut self.mp_recovery_pct,
                "MATTR_AVATAR_MDIA" | "MATTR_AVATAR_MDIA_2" | "MATTR_AVATAR_MDIA_3" | "MATTR_AVATAR_MDIA_4" => {
                    &mut self.ignore_defense_pct
                },
                "MATTR_STR" | "MATTR_TRADE_STR" | "MATTR_TRADE_STR_2" | "MATTR_TRADE_STR_3" => &mut self.strength,
                "MATTR_INT" | "MATTR_TRADE_INT" | "MATTR_TRADE_INT_2" | "MATTR_TRADE_INT_3" => &mut self.intelligence,
                "MATTR_HP" | "MATTR_TRADE_HP" | "MATTR_TRADE_HP_2" | "MATTR_TRADE_HP_3" => &mut self.hp,
                "MATTR_MP" | "MATTR_TRADE_MP" | "MATTR_TRADE_MP_2" | "MATTR_TRADE_MP_3" => &mut self.mp,
                "MATTR_NASRUN_UMDU" => &mut self.unique_damage_pct,
                "MATTR_HR" => &mut self.hit,
                "MATTR_ER" => &mut self.parry,
                "MATTR_CRITICAL" => &mut self.critical,
                "MATTR_BLOCKRATE" => &mut self.block,
                "MATTR_EVADE_CRITICAL" => &mut self.evade_critical,
                "MATTR_EVADE_BLOCK" => &mut self.evade_block,
                "MATTR_DUR" => &mut self.durability_pct,
                // One value for both, as the client's tooltip shows it.
                "MATTR_REGENHPMP" => {
                    self.hp_recovery_pct = self.hp_recovery_pct.saturating_add(value);
                    &mut self.mp_recovery_pct
                },
                "MATTR_RESIST_FROSTBITE" => {
                    self.resist[Freezing as usize] = self.resist[Freezing as usize].saturating_add(value);
                    &mut self.resist[Frostbite as usize]
                },
                "MATTR_RESIST_BURN" => &mut self.resist[Burn as usize],
                "MATTR_RESIST_ESHOCK" => &mut self.resist[ElectricShock as usize],
                "MATTR_RESIST_POISON" => &mut self.resist[Poison as usize],
                "MATTR_RESIST_ZOMBIE" => &mut self.resist[Zombie as usize],
                "MATTR_RESIST_CSMP" => &mut self.resist[Combustion as usize],
                "MATTR_RESIST_STUN" => &mut self.resist[Stun as usize],
                "MATTR_RESIST_DISEASE" => &mut self.resist[Disease as usize],
                "MATTR_RESIST_SLEEP" => &mut self.resist[Sleep as usize],
                "MATTR_RESIST_FEAR" => &mut self.resist[Fear as usize],
                _ => continue,
            };
            *field = field.saturating_add(value);
        }
    }

    pub(super) fn durability(self, base: u32) -> u32 {
        if base <= 1 {
            return base;
        }
        let bonus = if self.repair_invalid { 400 } else { 0 };
        // 1.696 truncates the signed change before adding it to the base.
        // A 15% loss on 47 points removes 7 and leaves 40.
        let pct = bonus + i64::from(self.durability_pct) - i64::from(self.loss_pct.min(50));
        let base = i64::from(base);
        (base + base * pct / 100).clamp(2, i64::from(u32::MAX)) as u32
    }
}

pub(crate) fn bonuses(magic: &[u64]) -> BlueBonuses {
    let mut bonuses = BlueBonuses::default();
    bonuses.absorb(magic);
    bonuses
}

pub(super) fn adjust_durability(base: u32, magic: &[u64]) -> u32 {
    if magic.is_empty() {
        return base;
    }
    bonuses(magic).durability(base)
}
