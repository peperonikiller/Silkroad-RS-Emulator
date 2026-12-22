use super::status::build_skill_buff;
use crate::{
    comp::{
        Health, Mana, exp::Leveled, inventory::PlayerInventory, player::StatPoints, skill::SkillBook,
        status::ActiveStatusEffects,
    },
    world::WorldData,
};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillType};
use silkroad_definitions::type_id::{ObjectEquippable, ObjectItem, ObjectType, ObjectWeaponType};
use silkroad_game_base::EquipmentSlot;
use std::collections::HashMap;

fn eligible(skill: &RefSkillData, inv: &PlayerInventory) -> bool {
    let equipped = |slot| {
        inv.get_equipment_item(slot)
            .and_then(|w| ObjectType::from_type_id(&w.reference.common.type_id))
    };
    if skill.id.starts_with("SKILL_CH_SWORD_PASSIVE_")
        && !matches!(
            equipped(EquipmentSlot::SecondaryWeapon),
            Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Shield(_))))
        )
    {
        return false;
    }
    let mut requirements = skill
        .weapon_requirements
        .iter()
        .flatten()
        .copied()
        .filter(|w| *w != ObjectWeaponType::None)
        .peekable();
    if requirements.peek().is_none() {
        return true;
    }
    matches!(equipped(EquipmentSlot::Weapon),Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Weapon(kind)))) if requirements.any(|w|w==kind))
}

pub(super) fn refresh(
    mut index: Local<Option<HashMap<(u32, u8), &'static RefSkillData>>>,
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
    let passives = index.get_or_insert_with(|| {
        WorldData::skills()
            .iter()
            .filter(|s| matches!(s.type_, SkillType::Passive) && s.group != 0)
            .map(|s| ((s.group, s.level), s))
            .collect()
    });
    for (book, inv, level, points, mut status) in &mut players {
        let base = points.stats();
        let lvl = level.current_level();
        status.passives = book
            .entries()
            .filter_map(|key| passives.get(&key))
            .filter(|s| eligible(s, inv))
            .map(|s| build_skill_buff(s, 0, base.max_health(lvl), base.max_mana(lvl)))
            .collect();
    }
}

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
