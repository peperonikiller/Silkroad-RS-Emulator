//! Upgraded guardian towers hurt the attackers around them.
use super::structures::{Kind, Structure};
use super::war::Wars;
use crate::agent::state::Dead;
use crate::comp::damage::Invincible;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::ext::ActionIdCounter;
use crate::game::free_pvp::Fighters;
use crate::game::instance::Warded;
use crate::game::recovery::Recovery;
use crate::game::status::{extract_skill_debuffs, roll_states};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_game_base::SpawningState;
use std::collections::HashMap;
use std::time::Duration;

/// What the skill of a tower does with each pulse.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pulse {
    /// `puls`
    every: Duration,
    /// `pdm2`, of the greatest health of the victim. The client has no text for
    /// this parameter. Monsters use it too, with 1 to 90.
    percent: u32,
    /// `efr`
    radius: f32,
    victims: usize,
}

impl Pulse {
    fn of(skill: &RefSkillData) -> Option<Self> {
        let find = |read: &dyn Fn(&SkillParam) -> Option<u32>| skill.params.iter().find_map(read);
        let every = find(&|param| match param {
            SkillParam::Interval(ms) if *ms > 0 => Some(*ms),
            _ => None,
        })?;
        let percent = find(&|param| match param {
            SkillParam::Extension { tag, values } if tag == "pdm2" => values.first().map(|percent| *percent as u32),
            _ => None,
        })?;
        let (radius, victims) = skill.params.iter().find_map(|param| match *param {
            SkillParam::AOE { origin: 3, area_size, unknown_type, .. } => Some((area_size, unknown_type)),
            _ => None,
        })?;
        Some(Self {
            every: Duration::from_millis(every.into()),
            percent: percent.min(100),
            radius: radius.into(),
            victims: victims.into(),
        })
    }
}

/// Column 83 of the character data. The first form of a tower has none.
#[cfg(not(test))]
fn skill_of(ref_id: u32) -> Option<&'static RefSkillData> {
    use crate::world::WorldData;
    let skills = &WorldData::characters().find_id(ref_id)?.skills;
    skills.first().and_then(|skill| WorldData::skills().find_id(*skill))
}

/// Most tests have no game data. The first lightning tower stuns nobody by chance here.
#[cfg(test)]
fn skill_of(ref_id: u32) -> Option<&'static RefSkillData> {
    use crate::game::status::tests::dummy_skill;
    static SKILL: std::sync::OnceLock<RefSkillData> = std::sync::OnceLock::new();
    (ref_id == 19537).then(|| {
        SKILL.get_or_init(|| {
            let params = vec![
                SkillParam::Interval(5_000),
                SkillParam::Extension { tag: "pdm2".into(), values: vec![5] },
                SkillParam::EffectLightning { unknown: 100, unknown_2: 100, unknown_3: 100 },
                SkillParam::AOE { origin: 3, area_type: 1, area_size: 250, unknown_type: 3, val1: 0, val2: 24 },
            ];
            dummy_skill(silkroad_data::skilldata::SkillType::Action, params)
        })
    })
}

type Enemy = (
    Entity,
    &'static GameEntity,
    &'static Player,
    &'static Position,
    &'static Health,
    &'static mut ActiveStatusEffects,
);

/// The client has no picture for these skills, only for those of a player on a
/// tower. So everybody around sees the health and the states of the victims.
#[allow(clippy::too_many_arguments)]
pub(super) fn strike(
    wars: Res<Wars>,
    towers: Query<(Entity, &GameEntity, &Structure, &Position, &Health)>,
    mut enemies: Query<Enemy, (Without<Recovery>, Without<Dead>, Without<Invincible>, Without<Warded>, Without<Structure>)>,
    fighters: Fighters,
    ids: Res<ActionIdCounter>,
    time: Res<Time>,
    mut next: Local<HashMap<Entity, Duration>>,
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    let now = time.elapsed();
    next.retain(|tower, _| towers.contains(*tower));
    for (tower, model, structure, center, points) in &towers {
        let fights = structure.kind == Kind::Tower
            && structure.stands()
            && !points.is_dead()
            && wars.rages(structure.fortress)
            && !wars.falling(structure.fortress);
        let skill = fights.then(|| skill_of(model.ref_id)).flatten();
        let Some((skill, pulse)) = skill.and_then(|skill| Some((skill, Pulse::of(skill)?))) else {
            next.remove(&tower);
            continue;
        };
        let due = next.entry(tower).or_insert(now + pulse.every);
        if now < *due {
            continue;
        }
        *due = now + pulse.every;
        let mut near: Vec<_> = enemies
            .iter()
            .filter(|(entity, _, player, place, health, _)| {
                player.character.state == SpawningState::Finished
                    && !player.character.gm
                    && !health.is_dead()
                    && place.copy_number() == center.copy_number()
                    && fighters.allowed(tower, *entity)
            })
            .map(|(entity, _, _, place, ..)| (center.distance_to(place), entity))
            .filter(|(gap, _)| *gap <= pulse.radius.powi(2))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, victim) in near.into_iter().take(pulse.victims) {
            let Ok((_, victim_model, _, _, health, mut status)) = enemies.get_mut(victim) else { continue };
            let amount = (u64::from(health.max_health) * u64::from(pulse.percent) / 100).max(1) as u32;
            let target = EntityReference(victim, *victim_model);
            damage.write(DamageReceiveEvent {
                primary: target,
                source: EntityReference(tower, *model),
                target,
                attack: SkillDefinition { origin: DamageOrigin::Effect, skill, instance: ids.next(), prepared: false },
                hits: vec![DamageHitInstance {
                    amount,
                    is_crit: false,
                    is_blocked: false,
                    is_knockdown: false,
                    is_knockback: false,
                }],
                threat_pct: 0,
            });
            // `Effect` is for damage that brings no state of its own.
            roll_states(extract_skill_debuffs(skill), skill, model.unique_id, &mut status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::upgrades::form;
    use super::*;
    use silkroad_game_base::BadStatusType;

    /// The four kinds in the forms two to four, and their states.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_towers_have_their_skills() {
        use crate::world::WorldData;
        use BadStatusType::*;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        let skills = |tower| &WorldData::characters().find_id(tower).unwrap().skills;
        assert!(skills(19536).iter().all(|skill| WorldData::skills().find_id(*skill).is_none()), "a guard tower");
        // The second state comes with the third or the fourth form.
        let kinds = [
            (19537, ElectricShock, Decay, 1),
            (19541, Burn, Weaken, 1),
            (19545, Frostbite, Freezing, 2),
            (19549, Poison, Combustion, 1),
        ];
        for (first, state, second, since) in kinds {
            for (level, percent) in (0..).zip([5, 8, 11]) {
                assert!(form(first + level).is_some());
                let skill = WorldData::skills().find_id(skills(first + level)[0]).unwrap();
                assert!(skill.id.starts_with("SKILL_FORT_STRUCTURE_"), "{}", skill.id);
                let pulse = Pulse::of(skill).unwrap();
                assert_eq!((pulse.every, pulse.percent, pulse.radius), (Duration::from_secs(5), percent, 250.));
                assert!([18, 24].contains(&pulse.victims));
                let states: Vec<_> = extract_skill_debuffs(skill).iter().map(|state| state.0).collect();
                let expected = if level < since { vec![state] } else { vec![state, second] };
                assert_eq!(states, expected, "{}", skill.id);
            }
        }
    }
}
