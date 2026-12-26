//! Taunts, skills that calm monsters, skills that strike everything around the
//! caster, and what the weapon in hand adds to a heal.
//!
//! The client prints these numbers, see "Hostility and heals" in docs/skill-parity.md.
use super::action::{afflict, debuff_threat};
use crate::{
    agent::{state::Dead, AgentSet},
    comp::{monster::Monster, player::Player, pos::Position, status::ActiveStatusEffects, EntityReference, GameEntity, Health},
    event::{DamageOrigin, DamageReceiveEvent},
    ext::{ActionIdCounter, Navmesh},
    game::{free_pvp::Fighters, recovery::Recovery, training::Venom},
    sync::SynchronizationCollector,
    world::{monster_data::is_town, WorldData},
};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::rarity::EntityRarityType;

/// Bits of the last number of `efr`: whom an area reaches.
const PLAYERS: u8 = 8;
const MONSTERS: u8 = 16;

fn extension(skill: &RefSkillData, name: &str) -> Option<u32> {
    skill.params.iter().find_map(|param| match param {
        SkillParam::Extension { tag, values } if tag == name => values.first().copied(),
        _ => None,
    })
}

fn share(percent: Option<u32>, attack: f32) -> u64 {
    (f64::from(percent.unwrap_or(0)) * f64::from(attack.max(0.0)) / 100.0).round() as u64
}

/// HP and MP that a heal of this caster gives, without the shares of the target.
pub(crate) fn heal_amount(skill: &RefSkillData, caster: Option<&ActiveStatusEffects>, hp: u32, mp: u32) -> (u32, u32) {
    let Some(caster) = caster else { return (hp, mp) };
    let weapon = weapon_heal(skill, caster);
    (super::training::heal(caster, skill, hp.saturating_add(weapon.0)), mp.saturating_add(weapon.1))
}

/// HP and MP that a heal gains from the weapon (`mwhh`, `mwmh`: "Weapon Magical Attack %d%%").
fn weapon_heal(skill: &RefSkillData, caster: &ActiveStatusEffects) -> (u32, u32) {
    let hp = skill.params.iter().find_map(|param| match *param {
        SkillParam::MWHH(percent) => Some(u32::from(percent)),
        _ => None,
    });
    let points = |percent| share(percent, caster.weapon_attack[1]).min(u32::MAX.into()) as u32;
    (points(hp), points(extension(skill, "mwmh")))
}

/// A skill that lowers the hostility of monsters.
pub(super) fn calms(skill: &RefSkillData) -> bool {
    extension(skill, "dtnt").is_some()
}

/// What one hit or one shout does to the hostility of a monster.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Temper {
    pub threat_pct: u64,
    /// Points on top of the damage.
    pub taunt: u64,
    /// Points that the monster loses towards its target.
    pub calm: u64,
}

impl Temper {
    pub fn of(event: &DamageReceiveEvent, attacker: &ActiveStatusEffects) -> Self {
        let skill = event.attack.skill;
        let stance = attacker.aggregate_modifiers().threat_pct.max(0.0) as u64;
        let mut temper = Self { threat_pct: event.threat_pct.saturating_mul(100 + stance) / 100, ..default() };
        // Later ticks of a poison do not taunt again. A pure debuff has no hits.
        if event.attack.origin != DamageOrigin::Direct && !event.hits.is_empty() {
            return temper;
        }
        let taunt = skill.params.iter().map(|param| match *param {
            SkillParam::IncreaseTaunt { taunt_value: points, .. } | SkillParam::TantUnkn { unknown: points, .. } => u64::from(points),
            _ => 0,
        }).sum::<u64>();
        temper.taunt = taunt + share(extension(skill, "pwtt"), attacker.weapon_attack[0]);
        if let Some(points) = extension(skill, "dtnt") {
            temper.calm = u64::from(points) + share(extension(skill, "mwdt"), attacker.weapon_attack[1]);
        }
        temper
    }
}

/// Noise and Water Harmony (`pola`, "Preemptive attack prevention (Level %d)"):
/// a monster up to that level does not start a fight. Uniques always do.
pub(super) fn ignores(player: &ActiveStatusEffects, monster: &Monster, identity: &GameEntity) -> bool {
    let limit = player.buffs.iter().map(|buff| buff.mods.quiet_level).max().unwrap_or(0);
    limit > 0
        && !matches!(monster.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
        && WorldData::characters().find_id(identity.ref_id).is_some_and(|data| u32::from(data.level) <= limit)
}

/// Reach, most victims and kinds of victims of a skill without damage.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Field {
    radius: f32,
    limit: usize,
    kinds: u8,
}

fn field(skill: &RefSkillData) -> Option<Field> {
    let mut found = None;
    for param in &skill.params {
        match *param {
            SkillParam::Attack { .. } | SkillParam::Duration(_) => return None,
            SkillParam::AOE { origin: 1, area_size, unknown_type: limit, val2, .. }
                if area_size > 0 && val2 as u8 & (PLAYERS | MONSTERS) != 0 =>
            {
                found = Some(Field { radius: area_size.into(), limit: limit.max(1).into(), kinds: val2 as u8 });
            },
            _ => {},
        }
    }
    found
}

/// Needs no target and strikes the enemies around the caster, like Howling Shout.
pub(super) fn strikes_around(skill: &RefSkillData) -> bool {
    !skill.requires_target && field(skill).is_some()
}

/// Reaches more enemies than the chosen one.
pub(super) fn spreads(skill: &RefSkillData) -> bool {
    skill.requires_target && field(skill).is_some_and(|field| field.limit > 1)
}

/// A shout, cloud or curse leaves its caster. `center` is the caster or the
/// chosen victim, who already has the effect.
#[derive(Message)]
pub(super) struct Strike {
    pub caster: EntityReference,
    pub center: Entity,
    pub skill: &'static RefSkillData,
    pub instance: u32,
}

#[allow(clippy::type_complexity)]
fn strike(
    mut casts: MessageReader<Strike>,
    mut victims: Query<
        (Entity, &GameEntity, &Position, &Health, &mut ActiveStatusEffects, Has<Monster>),
        (Or<(With<Monster>, With<Player>)>, Without<Dead>, Without<Recovery>),
    >,
    fighters: Fighters,
    nav: Res<Navmesh>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    for cast in casts.read() {
        let Some(field) = field(cast.skill) else { continue };
        let caster = cast.caster.0;
        let Ok(center) = victims.get(cast.center).map(|row| *row.2) else { continue };
        if is_town(center.location().region()) {
            continue;
        }
        let mut near: Vec<_> = victims.iter().filter_map(|(entity, identity, place, health, _, monster)| {
            let distance = center.distance_to(place);
            let kind = if monster { MONSTERS } else { PLAYERS };
            (entity != caster
                && entity != cast.center
                && field.kinds & kind != 0
                && !health.is_dead()
                && distance <= field.radius.powi(2)
                && place.copy_number() == center.copy_number()
                && !is_town(place.location().region())
                && (monster || fighters.splash_allowed(caster, entity))
                && nav.clear_segment(&center, place, |_| true))
            .then_some((distance, *identity, entity))
        }).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.unique_id.cmp(&b.1.unique_id)));
        // The chosen victim is one of those that the number allows.
        near.truncate(field.limit - usize::from(cast.center != caster));
        let venom = victims.get(caster).map_or_else(|_| default(), |row| Venom::of(row.4, cast.skill));
        for (_, identity, entity) in near {
            let Ok((.., health, mut status, monster)) = victims.get_mut(entity) else { continue };
            let max_health = health.max_health;
            afflict(cast.skill, cast.caster.1.unique_id, (entity, identity.unique_id), !monster, max_health, venom, &mut status, &ids, &collector);
            damage.write(debuff_threat(cast.caster, EntityReference(entity, identity), cast.skill, cast.instance));
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Strike>().add_systems(
        Update,
        strike.after(super::action::handle_action).after(AgentSet::Transition).before(AgentSet::Execute),
    );
}

#[cfg(test)]
#[path = "hostility_tests.rs"]
mod tests;
