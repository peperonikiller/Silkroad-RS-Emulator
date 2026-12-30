//! Complete 25-slot BadStatus (Debuffs, DoTs, Hard CC, Zombie Potion Inversion) engine
//! recovered from SR_GameServer.exe (Phase 1G / Phase 1W-E `PHASE_1W_E_BADSTATUS_22_TABLE.csv`).

use crate::balance::{SHOCK_PARRY_LOSS_PCT, SHORT_SIGHT_LEAVES, SLOWED_SPEED_SHARE};
use crate::combat_engine::CombatStatModifiers;
use std::collections::BTreeMap;

/// Exact 25 BadStatus bit slots matching SR_GameServer.exe (0x0056A750 / 0x3057 Status bitmask).
#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum BadStatusType {
    Freezing = 0,
    Frostbite = 1,
    ElectricShock = 2,
    Burn = 3,
    Poison = 4,
    Zombie = 5, // Inverts HP potion healing into HP damage (0x0055C436 / 0x0056767A)
    Sleep = 6,
    Bind = 7,
    Dull = 8,
    Fear = 9,
    ShortSight = 10,
    Bleed = 11,
    Petrify = 12,
    Darkness = 13,
    Stun = 14,
    Disease = 15,
    Confusion = 16,
    Decay = 17,
    Weaken = 18,
    Impotent = 19,
    Division = 20,
    Panic = 21,
    Combustion = 22,
    /// Only on the server. The client has no state for this bit (00B7EC14), it
    /// sees the fall in the hit itself.
    KnockDown = 23,
    /// The Bloody Trap of the warlock, `TIME_BOMB` in the client (00B7EC21).
    TimeBomb = 24,
}

impl BadStatusType {
    pub fn bit(self) -> u32 {
        1u32 << (self as u8)
    }

    pub fn is_dot(self) -> bool {
        matches!(
            self,
            Self::Burn | Self::Poison | Self::Bleed | Self::Combustion
        )
    }
}

#[derive(Copy, Clone, Debug)]
pub struct ActiveBadStatus {
    pub kind: BadStatusType,
    pub remaining_ms: u32,
    pub duration_ms: u32,
    pub tick_damage: u32,
    pub tick_interval_ms: u32,
    pub tick_accum_ms: u32,
    pub level: u8,
    pub source_unique_id: u32,
    /// Strength of a curse: points for Decay and Weaken, a distance for ShortSight, percent for
    /// Impotent, Division, Darkness, Disease, Panic and Bleed.
    pub amount: u32,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct BadStatusTickOutcome {
    pub dot_damage: u32,
    pub dot_source_uid: u32,
    pub mask_changed: bool,
}

/// Manages active debuffs/CC/DoTs on any living entity (Player or Monster).
#[derive(Clone, Debug, Default)]
pub struct BadStatusState {
    active: BTreeMap<BadStatusType, ActiveBadStatus>,
    applied: u32,
}

impl BadStatusState {
    /// Applies or refreshes a BadStatus. Returns true if the active bitmask changed.
    pub fn apply(
        &mut self,
        kind: BadStatusType,
        duration_ms: u32,
        tick_damage: u32,
        level: u8,
        source_unique_id: u32,
    ) -> bool {
        if duration_ms == 0 {
            return false;
        }
        self.applied |= kind.bit();
        let had = self.active.contains_key(&kind);
        let interval = match kind {
            BadStatusType::Burn | BadStatusType::Poison | BadStatusType::Bleed | BadStatusType::Combustion => 2000,
            _ => 0,
        };
        self.active.insert(
            kind,
            ActiveBadStatus {
                kind,
                remaining_ms: duration_ms,
                duration_ms,
                tick_damage,
                tick_interval_ms: interval,
                tick_accum_ms: 0,
                level: level.max(1),
                source_unique_id,
                amount: 0,
            },
        );
        !had
    }

    /// Applications since the last status sync, including refreshes of existing timers.
    pub fn take_applications(&mut self) -> u32 {
        std::mem::take(&mut self.applied)
    }

    /// Sets how strong an active curse is. `apply` starts it with no strength.
    pub fn set_amount(&mut self, kind: BadStatusType, amount: u32) {
        if let Some(entry) = self.active.get_mut(&kind) {
            entry.amount = amount;
        }
    }

    fn amount(&self, kind: BadStatusType) -> f32 {
        self.active.get(&kind).map_or(0.0, |entry| entry.amount as f32)
    }

    /// Removes a specific BadStatus. Returns true if it was active.
    pub fn cure(&mut self, kind: BadStatusType) -> bool {
        self.active.remove(&kind).is_some()
    }

    /// Clears all active BadStatus effects (e.g., on death or purification pill).
    pub fn clear_all(&mut self) -> bool {
        let had = !self.active.is_empty();
        self.active.clear();
        had
    }

    /// Ends every effect of these sources. The caller sends the new bitmask.
    pub fn end_from(&mut self, ended: impl Fn(u32) -> bool) {
        self.active.retain(|_, entry| !ended(entry.source_unique_id));
    }

    pub fn has_source(&self, source_unique_id: u32) -> bool {
        self.active.values().any(|entry| entry.source_unique_id == source_unique_id)
    }

    pub fn has(&self, kind: BadStatusType) -> bool {
        self.active.contains_key(&kind)
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    /// Bitmask serialized into 0x3057 `EntityBarUpdates::Status.effects`.
    pub fn bitmask_u32(&self) -> u32 {
        self.shown().fold(0u32, |mask, state| mask | state.kind.bit())
    }

    /// One level for every active state, by ascending bit. 0x3057 carries only some of them.
    pub fn active_levels(&self) -> Vec<u8> {
        self.shown().map(|state| state.level).collect()
    }

    /// Every active state with its level, by ascending bit.
    pub fn active(&self) -> impl Iterator<Item = (BadStatusType, u8)> + '_ {
        self.active.iter().map(|(&kind, entry)| (kind, entry.level))
    }

    /// Status detail records follow ascending mask bits in the owner's snapshot.
    pub fn in_bit_order(&self) -> impl Iterator<Item = &ActiveBadStatus> {
        self.shown()
    }

    fn shown(&self) -> impl Iterator<Item = &ActiveBadStatus> {
        self.active.values().filter(|state| state.kind != BadStatusType::KnockDown)
    }

    /// Hard CC that prevents initiating skills or basic attacks.
    pub fn is_action_blocked(&self) -> bool {
        self.has(BadStatusType::Stun)
            || self.has(BadStatusType::Sleep)
            || self.has(BadStatusType::Petrify)
            || self.has(BadStatusType::Freezing)
            || self.has(BadStatusType::KnockDown)
    }

    /// Hard CC or root that blocks movement.
    pub fn is_movement_blocked(&self) -> bool {
        self.is_action_blocked() || self.has(BadStatusType::Bind)
    }

    /// Part of the walking and running speed that is left. Two slowing states do not add up.
    pub fn speed_share(&self) -> f32 {
        if self.has(BadStatusType::Frostbite) || self.has(BadStatusType::Dull) {
            SLOWED_SPEED_SHARE
        } else {
            1.0
        }
    }

    /// What short sight leaves of a reach.
    pub fn reach(&self, reach: f32) -> f32 {
        (reach - self.amount(BadStatusType::ShortSight)).max(reach.min(SHORT_SIGHT_LEAVES))
    }

    /// Chance of another state: a disease raises it by its percentage.
    pub fn catching(&self, chance: f32) -> f32 {
        chance * (100.0 + self.amount(BadStatusType::Disease)) / 100.0
    }

    /// Part of a heal that arrives in a panic.
    pub fn heal_share(&self) -> f32 {
        1.0 - self.amount(BadStatusType::Panic).min(100.0) / 100.0
    }

    /// "You cannot select or attack the target you fear."
    pub fn fears(&self, unique_id: u32) -> bool {
        self.active.get(&BadStatusType::Fear).is_some_and(|entry| entry.source_unique_id == unique_id)
    }

    /// Receiving direct damage breaks Sleep, and a magical hit also Bind. Returns true if bitmask changed.
    pub fn on_damage_received(&mut self, magical: bool) -> bool {
        let released = magical && self.cure(BadStatusType::Bind);
        self.cure(BadStatusType::Sleep) || released
    }

    /// Advances active timers and returns accumulated DoT damage and mask-change flag.
    pub fn tick(&mut self, dt_ms: u32) -> BadStatusTickOutcome {
        self.tick_with_damage(dt_ms, |_, _| {})
    }

    /// Report each tick separately so simultaneous curses keep their own damage credit.
    pub fn tick_with_damage(&mut self, dt_ms: u32, mut hit: impl FnMut(u32, u32)) -> BadStatusTickOutcome {
        if self.active.is_empty() || dt_ms == 0 {
            return BadStatusTickOutcome::default();
        }
        let mut dot_damage = 0u32;
        let mut dot_source_uid = 0u32;
        let mut expired = Vec::new();

        for (&kind, entry) in self.active.iter_mut() {
            if entry.tick_interval_ms > 0 && entry.tick_damage > 0 {
                entry.tick_accum_ms = entry.tick_accum_ms.saturating_add(dt_ms);
                while entry.tick_accum_ms >= entry.tick_interval_ms {
                    entry.tick_accum_ms -= entry.tick_interval_ms;
                    dot_damage = dot_damage.saturating_add(entry.tick_damage);
                    dot_source_uid = entry.source_unique_id;
                    hit(dot_source_uid, entry.tick_damage);
                }
            }
            if dt_ms >= entry.remaining_ms {
                expired.push(kind);
            } else {
                entry.remaining_ms -= dt_ms;
            }
        }

        let mask_changed = !expired.is_empty();
        for kind in expired {
            self.active.remove(&kind);
        }

        BadStatusTickOutcome {
            dot_damage,
            dot_source_uid,
            mask_changed,
        }
    }

    /// Applies stat penalties from active debuffs into `CombatStatModifiers`.
    pub fn apply_modifiers(&self, mods: &mut CombatStatModifiers) {
        mods.damage_taken_pct += self.amount(BadStatusType::Division);
        mods.phy_def_curse += self.amount(BadStatusType::Decay);
        mods.mag_def_curse += self.amount(BadStatusType::Weaken);
        mods.damage_dealt_pct -= self.amount(BadStatusType::Impotent);
        if self.has(BadStatusType::ElectricShock) {
            mods.parry_rate_pct -= SHOCK_PARRY_LOSS_PCT;
        }
        mods.hit_rate_pct -= self.amount(BadStatusType::Darkness);
        mods.phy_def_pct -= self.amount(BadStatusType::Bleed);
        mods.mag_def_pct -= self.amount(BadStatusType::Bleed);
    }

    /// Mirrors Zombie HP Potion Inversion (0x0055C436 / 0x0056767A):
    /// Returns signed HP delta (`+heal` normally, `-heal` if `BadStatusType::Zombie` is active).
    pub fn resolve_hp_potion_delta(&self, heal_amount: u32) -> i32 {
        let amt = heal_amount.min(i32::MAX as u32) as i32;
        if self.has(BadStatusType::Zombie) {
            -amt
        } else {
            amt
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_dots_report_both_sources() {
        let mut bs = BadStatusState::default();
        assert!(bs.apply(BadStatusType::Burn, 5000, 40, 2, 99));
        assert!(bs.apply(BadStatusType::Poison, 5000, 20, 2, 88));
        let mut hits = Vec::new();
        let outcome = bs.tick_with_damage(2000, |id, amount| hits.push((id, amount)));
        hits.sort();
        assert_eq!(hits, [(88, 20), (99, 40)]);
        assert_eq!(outcome.dot_damage, 60);
    }

    #[test]
    fn dot_ticks_and_expires_cleanly() {
        let mut bs = BadStatusState::default();
        assert!(bs.apply(BadStatusType::Burn, 5000, 40, 2, 99));
        assert_eq!(bs.bitmask_u32(), 1 << 3);
        assert_eq!(bs.active_levels(), vec![2]);

        let t1 = bs.tick(2000);
        assert_eq!(t1.dot_damage, 40);
        assert_eq!(t1.dot_source_uid, 99);
        assert!(!t1.mask_changed);

        let t2 = bs.tick(3000);
        assert_eq!(t2.dot_damage, 40);
        assert!(t2.mask_changed);
        assert_eq!(bs.bitmask_u32(), 0);
    }

    #[test]
    fn each_curse_lowers_its_own_value_by_the_amount_of_the_skill() {
        let mods = |kind, amount| {
            let mut bs = BadStatusState::default();
            bs.apply(kind, 10_000, 0, 1, 1);
            bs.set_amount(kind, amount);
            let mut mods = CombatStatModifiers::default();
            bs.apply_modifiers(&mut mods);
            [mods.phy_def_curse, mods.mag_def_curse, mods.damage_dealt_pct, mods.damage_taken_pct]
        };
        assert_eq!(mods(BadStatusType::Decay, 17), [17., 0., 0., 0.]);
        assert_eq!(mods(BadStatusType::Weaken, 49), [0., 49., 0., 0.]);
        assert_eq!(mods(BadStatusType::Impotent, 35), [0., 0., -35., 0.]);
        assert_eq!(mods(BadStatusType::Division, 30), [0., 0., 0., 30.]);
        let mut bs = BadStatusState::default();
        bs.set_amount(BadStatusType::Decay, 17);
        assert!(bs.is_empty(), "an amount alone starts no curse");
    }

    #[test]
    fn the_effects_of_one_source_end_together() {
        let mut bs = BadStatusState::default();
        for (kind, damage, source) in
            [(BadStatusType::Stun, 0, 1), (BadStatusType::Burn, 9, 1), (BadStatusType::Bind, 0, 2)]
        {
            bs.apply(kind, 10_000, damage, 1, source);
        }
        bs.end_from(|source| source == 1);
        assert_eq!(bs.bitmask_u32(), BadStatusType::Bind.bit());
        assert_eq!((bs.has_source(1), bs.has_source(2), bs.is_action_blocked()), (false, true, false));
    }

    #[test]
    fn zombie_inverts_hp_potion_and_sleep_breaks_on_damage() {
        let mut bs = BadStatusState::default();
        bs.apply(BadStatusType::Zombie, 10_000, 0, 1, 7);
        bs.apply(BadStatusType::Sleep, 10_000, 0, 1, 7);
        assert_eq!(bs.resolve_hp_potion_delta(500), -500);
        assert!(bs.is_action_blocked());
        assert!(bs.on_damage_received(false));
        assert!(!bs.has(BadStatusType::Sleep));
        assert!(!bs.is_action_blocked());
    }

    #[test]
    fn only_a_magical_hit_ends_a_bind() {
        let mut bs = BadStatusState::default();
        bs.apply(BadStatusType::Bind, 10_000, 0, 1, 7);
        assert!(!bs.on_damage_received(false) && bs.is_movement_blocked());
        assert!(bs.on_damage_received(true) && !bs.is_movement_blocked());
        assert!(!bs.on_damage_received(true), "nothing is left to end");
    }

    #[test]
    fn darkness_bleeding_and_shock_lower_their_rates_and_end_with_the_state() {
        let mut bs = BadStatusState::default();
        for (kind, amount) in [(BadStatusType::Darkness, 30), (BadStatusType::Bleed, 20), (BadStatusType::ElectricShock, 0)] {
            bs.apply(kind, 10_000, 0, 1, 7);
            bs.set_amount(kind, amount);
        }
        let of = |bs: &BadStatusState| {
            let mut mods = CombatStatModifiers::default();
            bs.apply_modifiers(&mut mods);
            [mods.hit_rate_pct, mods.phy_def_pct, mods.mag_def_pct, mods.parry_rate_pct, mods.phy_atk_pct]
        };
        assert_eq!(of(&bs), [-30., -20., -20., -50., 0.]);
        bs.tick(10_000);
        assert_eq!(of(&bs), [0.; 5]);
    }

    #[test]
    fn short_sight_shortens_shots_and_no_blade() {
        let mut bs = BadStatusState::default();
        assert_eq!(bs.reach(180.), 180.);
        bs.apply(BadStatusType::ShortSight, 10_000, 0, 1, 7);
        bs.set_amount(BadStatusType::ShortSight, 59);
        assert_eq!([180., 100., 60., 18.].map(|reach| bs.reach(reach)), [121., 60., 60., 18.]);
    }

    #[test]
    fn disease_panic_and_fear_carry_their_numbers() {
        let mut bs = BadStatusState::default();
        assert_eq!((bs.catching(50.), bs.heal_share(), bs.fears(7)), (50., 1., false));
        for (kind, amount) in [(BadStatusType::Disease, 20), (BadStatusType::Panic, 50), (BadStatusType::Fear, 0)] {
            bs.apply(kind, 10_000, 0, 1, 7);
            bs.set_amount(kind, amount);
        }
        assert_eq!((bs.catching(50.), bs.heal_share()), (60., 0.5));
        assert!(bs.fears(7) && !bs.fears(8), "only whoever caused it");
        assert!(!bs.is_action_blocked());
    }
}
