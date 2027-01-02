//! Support casts for wild monsters. See docs/systems/monster-skills.md for local rules.
use crate::agent::state::Dead;
use crate::comp::{GameEntity, Health, monster::{Monster, SpawnedBy}, pos::Position,
    status::ActiveStatusEffects, visibility::Visibility};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::{action::{apply_buff, support::select_members}, recovery::Recovery,
    revival::Restore, status::build_skill_buff, toggles};
use crate::sync::{SynchronizationCollector, Update};
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam as P, TargetOption as T};
use silkroad_protocol::combat::{ActionType, PerformActionUpdate};

pub(crate) fn wild(origin: &SpawnedBy) -> bool {
    matches!(origin, SpawnedBy::Spawner(_) | SpawnedBy::Monster(_) | SpawnedBy::None
        | SpawnedBy::Test(_) | SpawnedBy::Quest(_) | SpawnedBy::Winter(..)
        | SpawnedBy::Scroll)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Buff,
    Heal(u32, u8),
}

// Match positive effects, not just column 68. Enemy traps, summons, curses and periodic
// damage can have a duration or a self flag too.
pub(crate) fn kind(skill: &RefSkillData) -> Option<Kind> {
    if !skill.target.contains(T::SELF) || skill.target.intersects(T::ENEMY_PLAYER | T::ENEMY_MONSTER | T::DEAD)
        || skill.next_in_chain.is_some() || skill.usage_chance == 0 {
        return None;
    }
    let mut timed = false;
    let mut effect = None;
    for param in &skill.params {
        match param {
            P::Duration(ms) if *ms > 0 => timed = true,
            P::AOE { origin: 1, area_type: 7, .. } => {}
            P::Extension { tag, .. } if tag == "mscc" => {}
            P::Heal { hp_abs, hp_percentage, .. } if effect.is_none() && (*hp_abs > 0 || *hp_percentage > 0) => {
                effect = Some(Kind::Heal(*hp_abs, *hp_percentage));
            }
            P::IncreaseDefense { .. } | P::IncreaseDamage { .. } | P::IncreaseHitRate { .. }
            | P::IncreaseCrit { .. } => effect = Some(Kind::Buff),
            P::Extension { tag, .. } if matches!(tag.as_str(), "defr" | "dmgr") => effect = Some(Kind::Buff),
            _ => return None,
        }
    }
    match (timed, effect) {
        (true, Some(Kind::Buff)) | (false, Some(Kind::Heal(..))) => effect,
        _ => None,
    }
}

pub(crate) fn available(skill: &RefSkillData, status: &ActiveStatusEffects) -> bool {
    kind(skill).is_some() && !status.buffs.iter().any(|b| b.skill_id == skill.ref_id)
}

fn area(skill: &RefSkillData) -> (u16, u8) {
    if skill.target.contains(T::ALLY) {
        for param in &skill.params {
            if let P::AOE { origin: 1, area_type: 7, area_size, unknown_type, .. } = *param {
                return (area_size, unknown_type.clamp(1, 8));
            }
        }
    }
    (0, 1)
}

fn strengthen(skill: &RefSkillData, token: u32, caster: u32, max_hp: u32) -> crate::comp::status::ActiveSkillBuff {
    let mut buff = build_skill_buff(skill, token, max_hp, 0);
    buff.origin.caster = caster;
    if skill.group == 0 {
        // Group zero must not cause every monster buff to dispel every other one.
        buff.group_id = 0x8000_0000 | skill.ref_id;
    }
    for param in &skill.params {
        if let P::Extension { tag, values } = param {
            if tag == "defr" {
                if let [physical, magical] = values[..] {
                    buff.mods.phy_def_pct += physical as f32;
                    buff.mods.mag_def_pct += magical as f32;
                }
            }
        }
    }
    buff
}

// Deferred from action so the same caster can also be a recipient. Recheck live state here.
pub(crate) fn release(
    In((caster, skill, effect)): In<(Entity, &'static RefSkillData, Kind)>,
    mut monsters: Query<(&GameEntity, &Position, &SpawnedBy, &mut Health, &mut ActiveStatusEffects),
        (With<Monster>, Without<Dead>, Without<Recovery>)>,
    views: Query<&Visibility>,
    nav: Res<Navmesh>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
) {
    let Ok((source, center, origin, hp, status)) = monsters.get(caster) else { return };
    if hp.is_dead() || !wild(origin) || status.is_action_blocked() || !available(skill, status) {
        return;
    }
    let uid = source.unique_id;
    let (radius, limit) = area(skill);
    let mut group = vec![caster];
    if radius > 0 && limit > 1 {
        if let Ok(view) = views.get(caster) {
            group.extend(view.entities_in_radius.iter().map(|seen| seen.0));
        }
    }
    let targets = select_members(&group, caster, radius, limit, 0, matches!(effect, Kind::Heal(..)), |e| {
        let (_, pos, origin, hp, status) = monsters.get(e).ok()?;
        let distance = center.distance_to(pos);
        if !wild(origin) || distance > f32::from(radius).powi(2) || is_town(pos.location().region())
            || status.buffs.iter().any(|b| b.skill_id == skill.ref_id)
            || (caster != e && nav.separated(center, pos)) {
            return None;
        }
        Some((distance, hp.current_health, hp.max_health))
    });
    collector.send_update(Update::update_all(caster,
        PerformActionUpdate::success(skill.ref_id, uid, uid, ids.next(), ActionType::None)));
    for (entity, _) in targets {
        let Ok((target, _, _, mut hp, mut status)) = monsters.get_mut(entity) else { continue };
        match effect {
            Kind::Heal(flat, pct) => {
                let amount = Restore::points(flat, pct, hp.max_health);
                let gain = toggles::heal_received(&status, amount).min(hp.max_health.saturating_sub(hp.current_health));
                if gain > 0 {
                    hp.regenerate(gain);
                }
            }
            Kind::Buff => {
                let buff = strengthen(skill, ids.next(), uid, hp.max_health);
                apply_buff(entity, target.unique_id, &mut status, buff, &collector);
            }
        }
    }
}
