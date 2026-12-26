//! Passives that improve other skills. A passive sets a named value (`setv`),
//! and only the skills that ask for the name (`getv`) gain from it.
//!
//! The client prints what each name means, see "Trained values" in docs/skill-parity.md.
use crate::comp::status::{ActiveSkillBuff, ActiveStatusEffects};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_game_base::BadStatusType;
use std::collections::HashMap;

/// Names besides the attack values, the bard values and those of stealth.
const NAMES: [&str; 20] = [
    "HLRU", "HLMD", "HLFS", "HLMI", "HLBP", "HLSM", "WIMD", "RIMD", "WIRU", "CBRA",
    "E2AH", "DGHR", "DGAA", "RPDU", "RPTU", "RPBU", "DTDR", "BSHP", "SAAA", "TRAA",
];

type Values = HashMap<String, u32>;

/// The second family of a passive continues the first, so the highest value counts.
pub(super) fn values<'a>(passives: impl Iterator<Item = &'a RefSkillData> + Clone) -> Values {
    let mut values = Values::new();
    let raises = passives.clone();
    for param in passives.flat_map(|skill| &skill.params) {
        if let SkillParam::SetValue { var, value, .. } = param {
            if NAMES.contains(&var.as_str()) {
                let entry = values.entry(var.clone()).or_default();
                *entry = (*entry).max(*value);
            }
        }
    }
    for skill in raises {
        let Some(&[percent]) = super::toggles::values(skill, "hwir") else { continue };
        for param in &skill.params {
            if let SkillParam::SetValue { var, .. } = param {
                let entry = values.entry(format!("{BERSERK}{var}")).or_default();
                *entry = (*entry).max(percent);
            }
        }
    }
    values
}

/// Before the name of a value: the berserk gain of the skills that ask for it.
const BERSERK: &str = "hwir:";

/// The berserk gain of a kill with this skill, in percent of the usual one.
pub(super) fn berserk(status: &ActiveStatusEffects, skill: &RefSkillData) -> u32 {
    skill.params.iter().filter_map(|param| match param {
        SkillParam::GetValue(name) => status.attack_values.get(&format!("{BERSERK}{name}")).copied(),
        _ => None,
    }).max().unwrap_or(100)
}

/// What `name` adds to this skill, 0 if the skill does not ask for it.
fn gain(values: &Values, skill: &RefSkillData, name: &str) -> u32 {
    let asks = skill.params.iter().any(|param| matches!(param, SkillParam::GetValue(asked) if asked == name));
    if asks { values.get(name).copied().unwrap_or(0) } else { 0 }
}

fn any(status: &ActiveStatusEffects, skill: &RefSkillData, names: &[&str]) -> u32 {
    names.iter().map(|name| gain(&status.attack_values, skill, name)).max().unwrap_or(0)
}

/// Percent of the MP that the wizard, warlock and cleric passives save.
pub(super) fn saved_mp(status: &ActiveStatusEffects, skill: &RefSkillData) -> u32 {
    any(status, skill, &["WIMD", "RIMD", "HLMD"])
}

/// Extra reach in tenths of a metre, the unit of the skill range.
pub(crate) fn reach(status: Option<&ActiveStatusEffects>, skill: &RefSkillData) -> f32 {
    status.map_or(0, |status| any(status, skill, &["WIRU", "CBRA"])) as f32
}

/// Points of hit rate for axe and dagger skills.
pub(crate) fn hit_rate(status: Option<&ActiveStatusEffects>, skill: &RefSkillData) -> f32 {
    status.map_or(0, |status| any(status, skill, &["E2AH", "DGHR"])) as f32
}

/// Points of physical attack for a dagger attack out of hiding.
pub(crate) fn ambush(status: Option<&ActiveStatusEffects>, skill: &RefSkillData) -> f32 {
    status.filter(|status| status.ambush || status.is_hiding()).map_or(0, |status| any(status, skill, &["DGAA"])) as f32
}

/// Points for a life drain, the direct damage of the warlock.
pub(crate) fn drain(status: Option<&ActiveStatusEffects>, skill: &RefSkillData) -> u32 {
    status.map_or(0, |status| any(status, skill, &["BSHP"]))
}

/// Points for every step of the chaos around a warlock.
pub(super) fn chaos(status: &ActiveStatusEffects, skill: &RefSkillData) -> u32 {
    any(status, skill, &["SAAA"])
}

/// Percent of time that the damage over time of a warlock lasts longer.
pub(super) fn longer(status: &ActiveStatusEffects, skill: &RefSkillData) -> u32 {
    any(status, skill, &["DTDR"])
}

/// HP of a heal after the passive of the cleric.
pub(super) fn heal(status: &ActiveStatusEffects, skill: &RefSkillData, hp: u32) -> u32 {
    (u64::from(hp) * u64::from(100 + any(status, skill, &["HLRU"])) / 100).min(u32::MAX.into()) as u32
}

/// What the caster adds to the poison and to the trap of a skill.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extra {
    damage: u32,
    strength: u32,
    pub trap: u32,
}

impl Extra {
    fn from_values(values: &Values, skill: &RefSkillData) -> Self {
        Self { damage: gain(values, skill, "RPDU"), strength: gain(values, skill, "RPTU"), trap: gain(values, skill, "TRAA") }
    }

    pub(super) fn of(status: &ActiveStatusEffects, skill: &RefSkillData) -> Self {
        Self::from_values(&status.attack_values, skill)
    }

    pub(super) fn mix(self, states: &mut [(BadStatusType, u8, u8, u32, u32)]) {
        for (_, _, level, _, damage) in states.iter_mut().filter(|state| state.0 == BadStatusType::Poison) {
            *level = u32::from(*level).saturating_add(self.strength).min(u8::MAX.into()) as u8;
            *damage = damage.saturating_add(self.damage);
        }
    }
}

/// Adds what the passives of the caster give to a new buff: stronger blessings
/// of the cleric, and more poison for a longer time on the blade of the rogue.
pub(super) fn improve(buff: &mut ActiveSkillBuff, skill: &RefSkillData, caster: &Values) {
    let value = |name| gain(caster, skill, name);
    let points = |name| value(name).min(u16::MAX.into()) as u16;
    buff.mods.strength.0 = buff.mods.strength.0.saturating_add(points("HLFS"));
    buff.mods.intelligence.0 = buff.mods.intelligence.0.saturating_add(points("HLMI"));
    buff.mods.phy_def_flat += value("HLBP") as f32;
    buff.mods.mag_def_flat += value("HLSM") as f32;
    buff.remaining_ms = buff.remaining_ms.saturating_add(value("RPBU"));
    Extra::from_values(caster, skill).mix(&mut buff.imbue_states);
}

#[cfg(test)]
#[path = "training_tests.rs"]
mod tests;
