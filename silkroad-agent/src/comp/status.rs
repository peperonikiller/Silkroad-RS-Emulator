use crate::{comp::{Health, Mana}, game::{alchemy::stones::BlueBonuses, disguise::is_monster, links::Link}, sync::Update};
use bevy::prelude::*;
use silkroad_data::{itemdata::RefItemData, skilldata::RefSkillData};
use silkroad_definitions::type_id::{ObjectEquippable, ObjectItem, ObjectType, ObjectWeaponType};
use silkroad_game_base::{balance::wall_loss, BadStatusState, BadStatusType, CombatStatModifiers, Stats};
use silkroad_protocol::world::{BuffAdded, EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate};

/// Time left of a buff that stays until something ends it.
pub(crate) const ENDLESS: u32 = u32::MAX;

/// The caster pays for this buff again when the time is over.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Upkeep {
    pub left_ms: u32,
}

/// Where a buff comes from. Buffs that nobody asks about leave it empty.
#[derive(Clone, Copy, Default)]
pub(crate) struct Origin {
    pub caster: u32,
    pub skill: Option<&'static RefSkillData>,
    /// On the caster of a skill that stays on.
    pub upkeep: Option<Upkeep>,
    /// Token of the song or dance of another player that gives this effect.
    pub source: Option<u32>,
    pub link: Option<Link>,
    pub wall: Option<Wall>,
}

/// An ice or fire wall (`pw`). It takes the hits of its kinds of damage until
/// its own health is gone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wall {
    /// 4 physical, 8 magical.
    pub kinds: u8,
    pub health: u32,
    pub absorption: u32,
}

impl Wall {
    /// Returns the damage that gets past.
    pub(crate) fn hold(&mut self, hit: u32, magical: bool) -> u32 {
        if self.kinds & if magical { 8 } else { 4 } == 0 {
            return hit;
        }
        let loss = wall_loss(hit, self.absorption);
        let past = if loss <= self.health {
            0
        } else {
            (u64::from(hit) * u64::from(loss - self.health) / u64::from(loss)) as u32
        };
        self.health = self.health.saturating_sub(loss);
        past
    }
}

impl std::fmt::Debug for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Origin")
            .field("caster", &self.caster)
            .field("skill", &self.skill.map(|skill| skill.ref_id))
            .field("upkeep", &self.upkeep)
            .field("source", &self.source)
            .field("link", &self.link)
            .field("wall", &self.wall)
            .finish()
    }
}

/// Active skill buff or weapon imbue on an entity (Player or Monster).
#[derive(Clone, Debug)]
pub(crate) struct ActiveSkillBuff {
    pub skill_id: u32,
    pub group_id: u32,
    pub token: u32,
    pub origin: Origin,
    pub buff_interference: u32,
    pub remaining_ms: u32,
    /// Part of the time that a passive of the caster added.
    pub longer_ms: u32,
    pub mods: CombatStatModifiers,
    pub imbue_min: u32,
    pub imbue_max: u32,
    /// Kind, chance, level, duration and damage of each state.
    pub imbue_states: Vec<(BadStatusType, u8, u8, u32, u32)>,
    pub is_imbue: bool,
    pub is_berserk: bool,
    pub bonus_hp: u32,
    pub bonus_mp: u32,
    /// Hides its bearer, or lets hidden players be seen.
    pub sight: Option<crate::game::stealth::SightEffect>,
}

impl ActiveSkillBuff {
    pub(crate) fn added(&self, bearer: u32) -> BuffAdded {
        BuffAdded {
            entity: bearer,
            skill_id: self.skill_id,
            token: self.token,
            own: self.origin.caster == bearer,
            longer_ms: self.longer_ms,
            scorned_by: self.origin.caster,
            remaining_ms: (self.remaining_ms != ENDLESS).then_some(self.remaining_ms),
        }
    }

    /// A passive of the caster makes it last longer.
    pub(crate) fn lengthen(&mut self, ms: u32) {
        self.remaining_ms = self.remaining_ms.saturating_add(ms);
        self.longer_ms = self.longer_ms.saturating_add(ms);
    }

    /// What the end of this buff costs (`chcr`, `cmcr`), in percent of what is
    /// left. It never kills.
    pub(crate) fn pay_end(&self, health: &mut Health, mana: Option<&mut Mana>) {
        let share = |of: u32, percent: u8| (u64::from(of) * u64::from(percent) / 100) as u32;
        let (hp, mp) = self.mods.end_loss_pct;
        if hp > 0 {
            let current = health.current_health;
            health.reduce(share(current, hp).min(current.saturating_sub(1)));
        }
        if let Some(mana) = mana.filter(|_| mp > 0) {
            mana.spend(share(mana.current_mana, mp));
        }
    }

    /// Tells the bearer and everybody who sees them.
    pub(crate) fn shown_on(&self, entity: Entity, bearer: u32) -> Update {
        Update::update_all(entity, self.added(bearer))
    }
}

/// Unified BadStatus (25-slot debuffs/DoTs/CC) + Active Skill Buffs/Imbues component
/// attached to both Players and Monsters.
#[derive(Component, Default, Clone, Debug)]
pub(crate) struct ActiveStatusEffects {
    pub equipment: crate::game::alchemy::stones::BlueBonuses,
    pub frenzy_until: Option<std::time::Duration>,
    pub bad_status: BadStatusState,
    pub buffs: Vec<ActiveSkillBuff>,
    pub passives: Vec<ActiveSkillBuff>,
    /// Attack values that learned passives set for skills which ask for them by name.
    pub attack_values: std::collections::HashMap<String, u32>,
    /// Middle of the physical and the magical attack of the weapon in hand.
    pub weapon_attack: [f32; 2],
    /// The running attack ended hiding.
    pub ambush: bool,
    /// The Bloody Trap on this fighter, together with the state `TimeBomb`.
    pub trap: Option<crate::game::hostility::Trap>,
    pub last_sent_bad_status_mask: u32,
    /// Players whose debuffs landed under the free PvP rule. Everything
    /// they caused must end with the fight, also after they logged out.
    pub player_sources: Vec<u32>,
    /// Token and source of the buffs in `buffs` that an enemy put there.
    pub curses: Vec<(u32, u32)>,
}

impl ActiveStatusEffects {
    /// The states of this body, as everybody around reads them.
    pub(crate) fn bars_update(&self, unique_id: u32) -> EntityBarsUpdate {
        EntityBarsUpdate {
            unique_id,
            source: EntityBarUpdateSource::Damage,
            updates: EntityBarUpdates::status(self.bad_status.bitmask_u32(), &self.bad_status.active_levels()),
        }
    }

    pub(crate) fn note_player_source(&mut self, source: u32) {
        if !self.player_sources.contains(&source) {
            self.player_sources.push(source);
        }
    }

    /// Inserts a new buff/imbue, replacing any conflicting existing buff (same skill, same group,
    /// another weapon imbue, or matching nonzero interference class). Returns tokens of removed buffs.
    pub(crate) fn add_or_replace_buff(&mut self, buff: ActiveSkillBuff) -> Vec<u32> {
        let mut removed_tokens = Vec::new();
        self.buffs.retain(|existing| {
            let conflicts = existing.skill_id == buff.skill_id
                || existing.group_id == buff.group_id
                || (buff.is_imbue && existing.is_imbue)
                || (buff.buff_interference != 0
                    && existing.buff_interference != 0
                    && existing.buff_interference == buff.buff_interference);
            if conflicts {
                removed_tokens.push(existing.token);
                false
            } else {
                true
            }
        });
        self.buffs.push(buff);
        removed_tokens
    }

    /// A timed curse of an enemy. It sits with the buffs, because the client
    /// shows it there, but its victim cannot switch it off.
    pub(crate) fn add_curse(&mut self, curse: ActiveSkillBuff, source: u32) -> Vec<u32> {
        let token = curse.token;
        let removed = self.add_or_replace_buff(curse);
        self.curses.retain(|(old, _)| !removed.contains(old));
        self.curses.push((token, source));
        removed
    }

    /// Who scorned this player: token of the curse, source and reach.
    pub(crate) fn scorn(&self) -> Option<(u32, u32, f32)> {
        self.curses.iter().rev().find_map(|&(token, source)| {
            let buff = self.buffs.iter().find(|buff| buff.token == token)?;
            (buff.mods.scorn_reach > 0.0).then_some((token, source, buff.mods.scorn_reach))
        })
    }

    /// Ends one curse.
    pub(crate) fn end_curse(&mut self, token: u32) {
        self.curses.retain(|&(old, _)| old != token);
        self.buffs.retain(|buff| buff.token != token);
    }

    /// Ends the curses of these sources and returns their tokens.
    pub(crate) fn end_curses_from(&mut self, ended: impl Fn(u32) -> bool) -> Vec<u32> {
        let (over, stay): (Vec<_>, Vec<_>) = self.curses.drain(..).partition(|&(_, source)| ended(source));
        self.curses = stay;
        let tokens: Vec<u32> = over.into_iter().map(|(token, _)| token).collect();
        self.buffs.retain(|buff| !tokens.contains(&buff.token));
        tokens
    }

    /// Chance in percent that is left for a state of this level. Each resistance counts on its own.
    pub(crate) fn resisted_chance(&self, kind: BadStatusType, level: u8, chance: u8) -> u8 {
        let left = self.buffs.iter().chain(&self.passives).filter_map(|buff| buff.mods.resistance)
            .filter(|r| r.mask & kind.bit() != 0 && level <= r.level)
            .fold(f32::from(chance.min(100)), |left, r| left * f32::from(100 - r.percent.min(100)) / 100.0);
        self.bad_status.catching(left).round().min(100.0) as u8
    }

    /// Strength that a state of this strength has on this body (`reat`, `bgra`: "Effect reduced").
    /// It stays a state, but a weaker cure ends it.
    pub(crate) fn weakened(&self, kind: BadStatusType, level: u8) -> u8 {
        let points: u32 = self.buffs.iter().chain(&self.passives).filter_map(|buff| buff.mods.state_reduction)
            .filter(|(mask, _)| mask & kind.bit() != 0).map(|(_, points)| points).sum();
        u32::from(level).saturating_sub(points).max(1) as u8
    }

    /// Cancels a buff matching either `skill_id` or `token` (used by `0x7074 CancelBuff`).
    /// The song of another player ends with that player, or by walking away.
    pub(crate) fn cancel_buff(&mut self, ref_id_or_token: u32) -> Option<ActiveSkillBuff> {
        let pos = self
            .buffs
            .iter()
            .position(|b| (b.skill_id == ref_id_or_token || b.token == ref_id_or_token)
                && b.origin.source.is_none()
                && !self.curses.iter().any(|&(token, _)| token == b.token))?;
        Some(self.buffs.remove(pos))
    }

    /// Advances active skill buff timers by `elapsed_ms`, returning expired buffs.
    pub(crate) fn tick_buffs(&mut self, elapsed_ms: u32) -> Vec<ActiveSkillBuff> {
        if elapsed_ms == 0 || self.buffs.is_empty() {
            return Vec::new();
        }
        let mut expired = Vec::new();
        let mut idx = 0;
        while idx < self.buffs.len() {
            if self.buffs[idx].remaining_ms == ENDLESS {
                idx += 1;
            } else if self.buffs[idx].remaining_ms <= elapsed_ms {
                expired.push(self.buffs.remove(idx));
            } else {
                self.buffs[idx].remaining_ms -= elapsed_ms;
                idx += 1;
            }
        }
        self.curses.retain(|(token, _)| !expired.iter().any(|buff| buff.token == *token));
        expired
    }

    /// Clears all debuffs and buffs (e.g., on entity death). Returns `(had_bad_status, removed_buff_tokens)`.
    pub(crate) fn clear_all(&mut self) -> (bool, Vec<u32>) {
        let had_bad = self.bad_status.clear_all();
        self.player_sources.clear();
        self.curses.clear();
        let tokens: Vec<u32> = self.buffs.drain(..).map(|b| b.token).collect();
        (had_bad, tokens)
    }

    /// Aggregates all active skill buffs and BadStatus debuff modifiers into a single `CombatStatModifiers`.
    pub(crate) fn aggregate_modifiers(&self) -> CombatStatModifiers {
        let mut mods = CombatStatModifiers::default();
        // "During monster transformation, buffs that influence damage are not
        // applied." What a stance costs stays, or the monster would spare it.
        let most = if is_monster(self) { 0.0 } else { f32::INFINITY };
        for buff in &self.buffs {
            mods.damage_dealt_pct += buff.mods.damage_dealt_pct.min(most);
            mods.phy_atk_pct += buff.mods.phy_atk_pct.min(most);
            mods.mag_atk_pct += buff.mods.mag_atk_pct.min(most);
            mods.phy_atk_flat += buff.mods.phy_atk_flat.min(most);
            mods.mag_atk_flat += buff.mods.mag_atk_flat.min(most);
        }
        for buff in &self.passives {
            mods.phy_atk_pct += buff.mods.phy_atk_pct;
            mods.mag_atk_pct += buff.mods.mag_atk_pct;
            mods.phy_atk_flat += buff.mods.phy_atk_flat;
            mods.mag_atk_flat += buff.mods.mag_atk_flat;
        }
        for buff in self.buffs.iter().chain(&self.passives) {
            mods.shield_def_loss_pct = mods.shield_def_loss_pct.max(buff.mods.shield_def_loss_pct);
            mods.phy_def_pct += buff.mods.phy_def_pct;
            mods.mag_def_pct += buff.mods.mag_def_pct;
            mods.phy_def_flat += buff.mods.phy_def_flat;
            mods.mag_def_flat += buff.mods.mag_def_flat;
            mods.hit_rate_flat += buff.mods.hit_rate_flat;
            mods.hit_rate_pct += buff.mods.hit_rate_pct;
            mods.parry_rate_flat += buff.mods.parry_rate_flat;
            mods.parry_rate_pct += buff.mods.parry_rate_pct;
            mods.crit_flat += buff.mods.crit_flat;
            mods.block_flat += buff.mods.block_flat;
            mods.speed_pct += buff.mods.speed_pct;
            if buff.mods.snow_shield_absorb_pct > mods.snow_shield_absorb_pct {
                mods.snow_shield_absorb_pct = buff.mods.snow_shield_absorb_pct;
            }
            mods.berserk_bonus += buff.mods.berserk_bonus;
            mods.shot_range += buff.mods.shot_range;
            mods.mp_saving_pct = mods.mp_saving_pct.max(buff.mods.mp_saving_pct);
            mods.heal_received_pct = mods.heal_received_pct.max(buff.mods.heal_received_pct);
            mods.max_hp_loss_pct = mods.max_hp_loss_pct.max(buff.mods.max_hp_loss_pct);
            mods.critical_evasion += buff.mods.critical_evasion;
            mods.threat_pct += buff.mods.threat_pct;
            mods.quiet_level = mods.quiet_level.max(buff.mods.quiet_level);
        }
        self.bad_status.apply_modifiers(&mut mods);
        mods
    }

    /// Adds the STR and INT of blessings to what the equipment gives. The client
    /// calls the second number the "maximum of target ability's %d%%".
    pub(crate) fn blessed(&self, mut gear: BlueBonuses, own: Stats) -> BlueBonuses {
        let gain = |(points, limit): (u16, u8), own: u16| match limit {
            0 => points,
            limit => points.min((u32::from(own) * u32::from(limit) / 100).min(u16::MAX.into()) as u16),
        };
        for buff in &self.buffs {
            gear.strength = gear.strength.saturating_add(gain(buff.mods.strength, own.strength()));
            gear.intelligence = gear.intelligence.saturating_add(gain(buff.mods.intelligence, own.intelligence()));
        }
        gear
    }

    /// Extra reach of a shot with this weapon. A blade gains nothing from a bow skill.
    pub(crate) fn shot_range(&self, weapon: Option<&RefItemData>) -> f32 {
        let shoots = weapon.is_some_and(|weapon| matches!(
            ObjectType::from_type_id(&weapon.common.type_id),
            Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Weapon(
                ObjectWeaponType::Bow | ObjectWeaponType::Crossbow
            ))))
        ));
        if shoots { self.buffs.iter().chain(&self.passives).map(|b| b.mods.shot_range).sum() } else { 0.0 }
    }

    pub(crate) fn active_imbue(&self) -> Option<&ActiveSkillBuff> {
        self.buffs.iter().find(|b| b.is_imbue && !is_monster(self))
    }

    /// The wall of this player, of which there is only one at a time.
    pub(crate) fn wall(&mut self) -> Option<&mut Wall> {
        self.buffs.iter_mut().find_map(|buff| buff.origin.wall.as_mut())
    }

    /// Damage of this kind that is left. Each absorption counts on its own.
    pub(crate) fn after_absorption(&self, damage: u32, magical: bool) -> u32 {
        let share = |mods: &CombatStatModifiers| if magical { mods.absorb_magical_pct } else { mods.absorb_physical_pct };
        self.buffs.iter().fold(damage as f32, |left, buff| left * (1.0 - share(&buff.mods).min(100.0) / 100.0)).round() as u32
    }

    pub(crate) fn snow_shield_pct(&self) -> f32 {
        self.buffs
            .iter()
            .map(|b| b.mods.snow_shield_absorb_pct)
            .fold(0.0f32, f32::max)
    }

    pub(crate) fn is_berserk(&self) -> bool {
        self.frenzy_until.is_some() || self.buffs.iter().any(|b| b.is_berserk)
    }

    pub(crate) fn is_action_blocked(&self) -> bool {
        self.bad_status.is_action_blocked()
    }

    pub(crate) fn is_movement_blocked(&self) -> bool {
        self.bad_status.is_movement_blocked()
    }

    pub(crate) fn total_bonus_hp(&self) -> u32 {
        self.buffs.iter().chain(&self.passives).map(|b| b.bonus_hp).sum()
    }

    pub(crate) fn total_bonus_mp(&self) -> u32 {
        self.buffs.iter().chain(&self.passives).map(|b| b.bonus_mp).sum()
    }
}
