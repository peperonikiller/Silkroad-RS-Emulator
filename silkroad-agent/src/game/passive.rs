use super::status::build_skill_buff;
use crate::{
    comp::{
        Health, Mana, exp::Leveled, inventory::PlayerInventory, player::StatPoints, skill::SkillBook,
        status::ActiveStatusEffects,
    },
    world::WorldData,
};
use bevy::prelude::*;
use silkroad_data::skilldata::{PassiveGear, RefSkillData, SkillParam, SkillType};
use std::collections::HashMap;

type PassiveIndex = HashMap<(u32, u8), (&'static RefSkillData, PassiveGear)>;

fn index_skills(skills: &'static silkroad_data::DataMap<RefSkillData>) -> PassiveIndex {
    skills
        .iter()
        .filter(|s| matches!(s.type_, SkillType::Passive) && s.group != 0)
        .map(|s| ((s.group, s.level), (s, PassiveGear::for_skill(s))))
        .collect()
}

/// Names that the client prints as "increase physical attack %d%%" (01049370).
const PHYSICAL_VALUES: [&str; 5] = ["E1SA", "E2SA", "E2AA", "CBAT", "DGAT"];
/// The same for magical attack.
const MAGICAL_VALUES: [&str; 8] = ["EAAT", "COAT", "FIAT", "LIAT", "DTAT", "BLAT", "MUAT", "HLAT"];

/// The second family of a passive continues the numbers of the first, so the
/// highest value counts and not the sum.
pub(crate) fn attack_values<'a>(passives: impl Iterator<Item = &'a RefSkillData>) -> HashMap<String, u32> {
    let mut values: HashMap<String, u32> = HashMap::new();
    for param in passives.flat_map(|skill| &skill.params) {
        if let SkillParam::SetValue { var, value, .. } = param {
            if PHYSICAL_VALUES.contains(&var.as_str()) || MAGICAL_VALUES.contains(&var.as_str())
                || super::stealth::VALUES.contains(&var.as_str())
            {
                let entry = values.entry(var.clone()).or_default();
                *entry = (*entry).max(*value);
            }
        }
    }
    values
}

/// Percent that the passives of this fighter add to the attack of `skill`.
pub(crate) fn attack_bonus(status: &ActiveStatusEffects, skill: &RefSkillData, magical: bool) -> f32 {
    let names: &[&str] = if magical { &MAGICAL_VALUES } else { &PHYSICAL_VALUES };
    skill.params.iter().filter_map(|param| match param {
        SkillParam::GetValue(name) if names.contains(&name.as_str()) => status.attack_values.get(name),
        _ => None,
    }).max().map_or(0.0, |&percent| percent as f32)
}

fn update_passives(
    passives: &PassiveIndex,
    book: &SkillBook,
    inv: &PlayerInventory,
    level: &Leveled,
    points: &StatPoints,
    status: &mut ActiveStatusEffects,
) {
    let lvl = level.current_level();
    status.equipment = super::combat_stats::equipment_bonuses(Some(inv));
    status.weapon_attack = inv.weapon().filter(|item| !item.broken()).map_or([0.0; 2], |item| {
        let bonus = item.reference.bonuses(super::devil::wire_variance(item), item.upgrade_level());
        [bonus.physical_attack, bonus.magical_attack].map(|[low, high]| (low + high) / 2.0)
    });
    let (hp, mp) = status.equipment.limits(points.stats(), lvl);
    let equipped = |slot| {
        inv.get_equipment_item(slot)
            .filter(|item| !item.broken())
            .map(|item| item.reference.common.type_id)
    };
    let active: Vec<&RefSkillData> = book
        .entries()
        .filter_map(|key| passives.get(&key))
        .filter(|(_, gear)| gear.matches(equipped))
        .map(|(s, _)| *s)
        .collect();
    status.attack_values = attack_values(active.iter().copied());
    status.attack_values.extend(super::toggles::bard_values(active.iter().copied()));
    status.attack_values.extend(super::training::values(active.iter().copied()));
    status.passives = active.into_iter().map(|s| build_skill_buff(s, 0, hp, mp)).collect();
    // Socket passives follow equipment changes without teaching the skill.
    let mut applied = std::collections::HashSet::new();
    for (_, item) in inv.equipment_items().filter(|(_, item)| !item.broken()) {
        for &word in item.sockets.iter().filter(|&&word| word > 0) {
            if let Some(skill) = WorldData::skills().find_id(word as u32) {
                if matches!(skill.type_, SkillType::Passive)
                    && skill.id.starts_with("SKILL_ITEM_ETC_SOCKET_STONE_")
                    && applied.insert(skill.group)
                {
                    status.passives.push(build_skill_buff(skill, 0, hp, mp));
                }
            }
        }
    }
}

/// What the learned passives give to somebody with this equipment.
#[cfg(test)]
pub(crate) fn passives_for_test(
    skills: &'static silkroad_data::DataMap<RefSkillData>, book: &SkillBook, inv: &PlayerInventory, level: &Leveled,
    points: &StatPoints,
) -> ActiveStatusEffects {
    let mut status = ActiveStatusEffects::default();
    update_passives(&index_skills(skills), book, inv, level, points, &mut status);
    status
}

fn passive_index() -> &'static PassiveIndex {
    static INDEX: std::sync::OnceLock<PassiveIndex> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| index_skills(WorldData::skills()))
}

/// The spawn packet and the first world tick must use the same limits. Clamping
/// to equipment alone first would permanently discard HP or MP from passives.
pub(crate) fn on_login(
    book: &SkillBook,
    inv: &PlayerInventory,
    level: &Leveled,
    points: &StatPoints,
) -> ActiveStatusEffects {
    let mut status = ActiveStatusEffects::default();
    update_passives(passive_index(), book, inv, level, points, &mut status);
    status
}

pub(super) fn refresh(
    mut players: Query<
        (
            &SkillBook,
            &PlayerInventory,
            &Leveled,
            &StatPoints,
            &mut ActiveStatusEffects,
        ),
        Or<(
            Changed<SkillBook>,
            Changed<PlayerInventory>,
            Changed<Leveled>,
            Changed<StatPoints>,
            Added<ActiveStatusEffects>,
        )>,
    >,
) {
    let passives = passive_index();
    for (book, inv, level, points, mut status) in &mut players {
        update_passives(passives, book, inv, level, points, &mut status);
    }
}

#[cfg(test)]
#[path = "passive_tests.rs"]
mod tests;

pub(super) fn sync_limits(
    mut q: Query<
        (&Leveled, &StatPoints, &ActiveStatusEffects, &mut Health, &mut Mana),
        Or<(Changed<ActiveStatusEffects>, Changed<Leveled>)>,
    >,
) {
    for (level, stats, status, mut hp, mut mp) in &mut q {
        let lvl = level.current_level();
        let (h, m) = super::combat_stats::vital_limits(lvl, stats, status.equipment, Some(status));
        if hp.max_health != h {
            hp.increase_max(h);
        }
        if mp.max_mana != m {
            mp.increase_max(m);
        }
        if hp.current_health > h {
            let excess = hp.current_health - h;
            hp.reduce(excess);
        }
        if mp.current_mana > m {
            let excess = mp.current_mana - m;
            mp.spend(excess);
        }
    }
}
