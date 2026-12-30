//! Taunts, skills that calm monsters, skills that strike everything around the
//! caster, and what the weapon in hand adds to a heal.
//!
//! The client prints these numbers, see "Hostility and heals" in docs/skill-parity.md.
use super::action::{afflict, debuff_threat};
use super::fortress::guards::Guard;
use crate::{
    agent::{goal::{AgentGoal, GoalTracker}, state::{AgentState, AgentStateQueue, Dead, Transition}, AgentSet},
    comp::{damage::DamageReceiver, monster::{Monster, RandomStroll}, player::Player, pos::Position, status::ActiveStatusEffects, EntityReference, GameEntity, Health},
    event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition},
    ext::{ActionIdCounter, Navmesh},
    game::{free_pvp::Fighters, recovery::Recovery, training::Extra},
    sync::{SynchronizationCollector, Update},
    world::{monster_data::is_town, EntityLookup, WorldData},
};
use bevy::prelude::*;
use rand::RngExt;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_protocol::world::SingleBuffRemoved;
use silkroad_game_base::{balance::{TRAP_FUSES_MS, TRAP_MOST_OF_A_PLAYER_PCT}, BadStatusType};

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
        let companion = matches!(event.attack.origin, DamageOrigin::Companion(_));
        let stance = if companion { 0 } else { attacker.aggregate_modifiers().threat_pct.max(0.0) as u64 };
        let mut temper = Self { threat_pct: event.threat_pct.saturating_mul(100 + stance) / 100, ..default() };
        // Later ticks of a poison do not taunt again. A pure debuff has no hits.
        if !companion && event.attack.origin != DamageOrigin::Direct && !event.hits.is_empty() {
            return temper;
        }
        let taunt = skill.params.iter().map(|param| match *param {
            SkillParam::IncreaseTaunt { taunt_value: points, .. } | SkillParam::TantUnkn { unknown: points, .. } => u64::from(points),
            _ => 0,
        }).sum::<u64>();
        temper.taunt = taunt;
        if companion {
            for param in &skill.params {
                if let SkillParam::IncreaseTaunt { aggro_percent, .. } = *param {
                    temper.threat_pct = temper.threat_pct.max(100 + u64::from(aggro_percent));
                }
            }
            return temper;
        }
        temper.taunt += share(extension(skill, "pwtt"), attacker.weapon_attack[0]);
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
                && (if monster { !fighters.spares(caster, entity) } else { fighters.splash_allowed(caster, entity) })
                && nav.clear_segment(&center, place, |_| true))
            .then_some((distance, *identity, entity))
        }).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.unique_id.cmp(&b.1.unique_id)));
        // The chosen victim is one of those that the number allows.
        near.truncate(field.limit - usize::from(cast.center != caster));
        let extra = victims.get(caster).map_or_else(|_| default(), |row| Extra::of(row.4, cast.skill));
        for (_, identity, entity) in near {
            let Ok((.., health, mut status, monster)) = victims.get_mut(entity) else { continue };
            let max_health = health.max_health;
            afflict(cast.skill, cast.caster, (entity, identity.unique_id), !monster, max_health, extra, &mut status, &ids, &collector);
            damage.write(debuff_threat(cast.caster, EntityReference(entity, identity), cast.skill, cast.instance));
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Strike>().add_systems(
        Update,
        (strike, explode, scorned).chain().after(super::action::handle_action).after(AgentSet::Transition).before(AgentSet::Execute),
    );
}

/// How far a tempted monster looks for another one.
const TEMPTED_SIGHT: f32 = 300.0;

/// Temptation (`ca`): an ordinary monster attacks the monsters around it for a
/// while. Then it goes back to the player it hates most, or home.
#[allow(clippy::type_complexity)]
pub(super) fn tempted(
    mut monsters: Query<
        (Entity, &Monster, &Position, &RandomStroll, &DamageReceiver, &mut ActiveStatusEffects, &mut GoalTracker, &mut AgentStateQueue, Has<Guard>),
        Without<Dead>,
    >,
    others: Query<(Entity, &Position), (With<Monster>, Without<Dead>)>,
    players: Query<&Position, (With<Player>, Without<Dead>, Without<Recovery>)>,
    lookup: Res<EntityLookup>,
    nav: Res<Navmesh>,
) {
    for (entity, monster, place, stroll, hated, mut status, mut goal, mut queue, guard) in &mut monsters {
        let target = goal.attack_target();
        let after_monster = target.is_some_and(|target| others.contains(target));
        let mut charmed = status.bad_status.has(BadStatusType::Confusion);
        if charmed && (guard || monster.rarity.kind() != EntityRarityType::Normal) {
            status.bad_status.cure(BadStatusType::Confusion);
            charmed = false;
        }
        let next = if charmed {
            if after_monster {
                continue;
            }
            others.iter()
                .filter(|&(other, there)| other != entity && there.copy_number() == place.copy_number())
                .map(|(other, there)| (place.distance_to(there), other, there))
                .filter(|&(distance, _, there)| distance <= TEMPTED_SIGHT.powi(2) && stroll.in_pursuit_area(there.location())
                    && nav.clear_segment(place, there, |_| true))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, other, _)| other)
        } else if after_monster {
            hated.all_attackers()
                .filter_map(|uid| Some((hated.total_damage_of(uid), lookup.get_entity_for_id(uid)?)))
                .filter(|&(_, player)| players.get(player).is_ok_and(|there| there.copy_number() == place.copy_number() && stroll.in_pursuit_area(there.location())))
                .max_by_key(|&(damage, _)| damage)
                .map(|(_, player)| player)
        } else {
            continue;
        };
        match next {
            Some(next) => goal.switch_goal(AgentGoal::attacking(next)),
            None if target.is_some() => goal.reset(),
            None => continue,
        }
        queue.push(Transition::force(AgentState::Idle));
    }
}

/// Whoever was scorned attacks nobody but the rogue, until it wears off or the
/// two are too far apart. Orders for another target turn back to the rogue.
#[allow(clippy::type_complexity)]
fn scorned(
    mut players: Query<(Entity, &mut ActiveStatusEffects, &mut GoalTracker), (With<Player>, Without<Dead>, Without<Recovery>)>,
    places: Query<&Position, Without<Dead>>,
    lookup: Res<EntityLookup>,
    fighters: Fighters,
    collector: Res<SynchronizationCollector>,
) {
    for (player, mut status, mut goal) in &mut players {
        let Some((token, source, reach)) = status.scorn() else { continue };
        let rogue = lookup.get_entity_for_id(source).filter(|&rogue| {
            let (Ok(here), Ok(there)) = (places.get(player), places.get(rogue)) else { return false };
            fighters.allowed(player, rogue) && here.copy_number() == there.copy_number() && here.distance_to(there) <= reach.powi(2)
        });
        let Some(rogue) = rogue else {
            status.end_curse(token);
            collector.send_update(Update::update_all(player, SingleBuffRemoved { count: 1, token }));
            continue;
        };
        if goal.attack_target().is_some_and(|target| target != rogue) {
            goal.switch_goal(AgentGoal::attacking(rogue));
        }
    }
}

/// A Bloody Trap (`tb`): a mask, a chance, a level and the damage.
#[derive(Clone, Copy)]
pub(crate) struct Trap {
    source: EntityReference,
    skill: &'static RefSkillData,
    damage: u32,
    left_ms: u32,
}

impl std::fmt::Debug for Trap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "trap {} of {}: {} in {} ms", self.skill.ref_id, self.source.1.unique_id, self.damage, self.left_ms)
    }
}

impl Trap {
    /// Rolls the trap of this skill, if it has one. A new trap replaces the old one.
    pub(super) fn plant(skill: &'static RefSkillData, source: EntityReference, more: u32, status: &mut ActiveStatusEffects) {
        let found = skill.params.iter().find_map(|param| match param {
            SkillParam::Extension { tag, values } if tag == "tb" => match values[..] {
                [_, chance, level, damage] => Some((chance.min(100) as u8, level.clamp(1, 255) as u8, damage)),
                _ => None,
            },
            _ => None,
        });
        let Some((chance, level, damage)) = found else { return };
        let mut rng = rand::rng();
        if rng.random_range(0u8..100) >= status.resisted_chance(BadStatusType::TimeBomb, level, chance) {
            return;
        }
        let left_ms = TRAP_FUSES_MS[rng.random_range(0..TRAP_FUSES_MS.len())];
        // The state outlives the fuse a little, so that only a cure ends it early.
        status.bad_status.apply(BadStatusType::TimeBomb, left_ms + 1_000, 0, level, source.1.unique_id);
        status.trap = Some(Self { source, skill, damage: damage.saturating_add(more), left_ms });
    }
}

type Trapped<'w, 's> = Query<'w, 's,
    (Entity, &'static GameEntity, &'static Position, &'static Health, &'static mut ActiveStatusEffects, Has<Monster>),
    (Or<(With<Monster>, With<Player>)>, Without<Dead>, Without<Recovery>),
>;

/// Every trap hurts its bearer alone. The stronger ranks plant several at once.
fn explode(
    time: Res<Time>,
    mut victims: Trapped,
    fighters: Fighters,
    ids: Res<ActionIdCounter>,
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    let dt = time.delta().as_millis().min(u32::MAX.into()) as u32;
    let mut due = Vec::new();
    for (entity, identity, place, health, mut status, monster) in &mut victims {
        let Some(mut trap) = status.trap else { continue };
        // Cured, or its bearer died in between.
        if !status.bad_status.has(BadStatusType::TimeBomb) {
            status.trap = None;
        } else if trap.left_ms > dt {
            trap.left_ms -= dt;
            status.trap = Some(trap);
        } else {
            status.trap = None;
            status.bad_status.cure(BadStatusType::TimeBomb);
            if health.is_dead() || is_town(place.location().region()) {
                continue;
            }
            let most = (u64::from(health.max_health) * u64::from(TRAP_MOST_OF_A_PLAYER_PCT) / 100) as u32;
            let amount = if monster { trap.damage } else { trap.damage.min(most) };
            due.push((EntityReference(entity, *identity), monster, amount, trap));
        }
    }
    for (target, monster, amount, trap) in due {
        let caster = trap.source.0;
        // The warlock may have left, come back as somebody else, or made peace.
        if !victims.get(caster).is_ok_and(|row| row.1.unique_id == trap.source.1.unique_id)
            || !(monster && !fighters.spares(caster, target.0) || fighters.rule_allows(caster, target.0))
        {
            continue;
        }
        damage.write(DamageReceiveEvent {
            primary: target,
            source: trap.source,
            target,
            attack: SkillDefinition { origin: DamageOrigin::BloodyTrap, skill: trap.skill, instance: ids.next(), prepared: false },
            hits: vec![DamageHitInstance { amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false }],
            threat_pct: 100,
        });
    }
}

#[cfg(test)]
#[path = "hostility_tests.rs"]
mod tests;
