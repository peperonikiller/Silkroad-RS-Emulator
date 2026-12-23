use super::status::build_skill_buff;
use crate::{
    comp::{
        Health, Mana, exp::Leveled, inventory::PlayerInventory, player::StatPoints, skill::SkillBook,
        status::ActiveStatusEffects,
    },
    world::WorldData,
};
use bevy::prelude::*;
use silkroad_data::skilldata::{PassiveGear, RefSkillData, SkillType};
use std::collections::HashMap;

type PassiveIndex = HashMap<(u32, u8), (&'static RefSkillData, PassiveGear)>;

fn index_skills(skills: &'static silkroad_data::DataMap<RefSkillData>) -> PassiveIndex {
    skills
        .iter()
        .filter(|s| matches!(s.type_, SkillType::Passive) && s.group != 0)
        .map(|s| ((s.group, s.level), (s, PassiveGear::for_skill(s))))
        .collect()
}

fn update_passives(
    passives: &PassiveIndex,
    book: &SkillBook,
    inv: &PlayerInventory,
    level: &Leveled,
    points: &StatPoints,
    status: &mut ActiveStatusEffects,
) {
    let base = points.stats();
    let lvl = level.current_level();
    let equipped = |slot| {
        inv.get_equipment_item(slot)
            .filter(|item| !item.broken())
            .map(|item| item.reference.common.type_id)
    };
    status.passives = book
        .entries()
        .filter_map(|key| passives.get(&key))
        .filter(|(_, gear)| gear.matches(equipped))
        .map(|(s, _)| build_skill_buff(s, 0, base.max_health(lvl), base.max_mana(lvl)))
        .collect();
}

pub(super) fn refresh(
    mut index: Local<Option<PassiveIndex>>,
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
    let passives = index.get_or_insert_with(|| index_skills(WorldData::skills()));
    for (book, inv, level, points, mut status) in &mut players {
        update_passives(passives, book, inv, level, points, &mut status);
    }
}

#[cfg(test)]
#[path = "passive_tests.rs"]
mod tests;

pub(super) fn sync_limits(
    mut q: Query<(&Leveled, &StatPoints, &ActiveStatusEffects, &mut Health, &mut Mana), Changed<ActiveStatusEffects>>,
) {
    for (level, stats, status, mut hp, mut mp) in &mut q {
        let lvl = level.current_level();
        let h = stats.stats().max_health(lvl).saturating_add(status.total_bonus_hp());
        let m = stats.stats().max_mana(lvl).saturating_add(status.total_bonus_mp());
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
