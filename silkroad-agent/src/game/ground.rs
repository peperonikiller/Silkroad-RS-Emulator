//! Skills that lie on the ground: the fire trap of the wizard and the poison
//! field of the rogue. The client draws them as objects of their own
//! (`CISkillObj`), see "Traps and fields" in docs/skill-parity.md.
use super::{
    action::{afflict, debuff_threat},
    free_pvp::Fighters,
    recovery::Recovery,
    stealth::Hidden,
    training::Extra,
};
use crate::{
    agent::{state::Dead, system::trap_hit, AgentSet},
    comp::{exp::Leveled, inventory::PlayerInventory, mastery::MasteryKnowledge, monster::Monster, player::{Player, StatPoints}, pos::Position,
           status::ActiveStatusEffects, EntityReference, GameEntity, Health},
    event::{DamageOrigin, DamageReceiveEvent, SkillDefinition},
    ext::{ActionIdCounter, EntityIdPool, Navmesh},
    sync::SynchronizationCollector,
    world::monster_data::is_town,
};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_protocol::spawn::SKILL_OBJECT_REF;

/// Bits of the last number of `efr`: whom an area reaches.
const PLAYERS: u32 = 8;
const MONSTERS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Circle {
    /// World units, ten to the metre.
    radius: f32,
    limit: usize,
    /// Percent that everybody but the nearest victim is spared.
    loss: u32,
    kinds: u32,
}

/// What a skill leaves on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Plan {
    /// Goes off once somebody steps into the first circle and burns the second.
    Trap { step: Circle, blast: Circle, lasts_ms: u32, leash: f32, level: u8 },
    Field { around: Circle, lasts_ms: u32, every_ms: u32 },
}

impl Plan {
    fn of(skill: &RefSkillData) -> Option<Self> {
        let circle = |wanted| {
            skill.params.iter().find_map(|param| match *param {
                SkillParam::AOE { origin, area_size, unknown_type, val1, val2, .. }
                    if origin == wanted && area_size > 0 && u32::from(val2) & (PLAYERS | MONSTERS) != 0 =>
                {
                    Some(Circle {
                        radius: area_size.into(),
                        limit: unknown_type.max(1).into(),
                        loss: val1.min(100),
                        kinds: val2.into(),
                    })
                },
                _ => None,
            })
        };
        let on_ground = circle(3)?;
        let (mut lasts_ms, mut every_ms, mut leash, mut level, mut trap) = (0, 0, 0, 1, false);
        for param in &skill.params {
            match param {
                SkillParam::Duration(ms) => lasts_ms = *ms,
                SkillParam::Interval(ms) => every_ms = *ms,
                SkillParam::Invisible { kind, level: hidden, .. } if kind & Hidden::TRAP != 0 => level = *hidden,
                SkillParam::Extension { tag, .. } if tag == "trap" => trap = true,
                SkillParam::Linked { distance, .. } => leash = distance.map_or(0, |distance| distance.get()),
                _ => {},
            }
        }
        if trap {
            let leash = if leash == 0 { f32::INFINITY } else { leash as f32 };
            return Some(Self::Trap { step: on_ground, blast: circle(1).unwrap_or(on_ground), lasts_ms, leash, level });
        }
        (every_ms > 0).then(|| Self::Field {
            around: on_ground,
            lasts_ms,
            every_ms,
        })
    }
}

/// The only monsters that step into a trap of a quest. Skills without `qest` have none.
fn prey(skill: &RefSkillData) -> Option<&[u32]> {
    skill.params.iter().find_map(|param| match param {
        SkillParam::Extension { tag, values } if tag == "qest" => values.get(1..),
        _ => None,
    })
}

/// Lies on the ground instead of flying at somebody.
pub(super) fn lies(skill: &RefSkillData) -> bool {
    Plan::of(skill).is_some()
}

#[derive(Message)]
pub(crate) struct Plant {
    pub planter: EntityReference,
    pub skill: &'static RefSkillData,
}

/// A trap of a quest caught something. What that means is up to the quest.
#[derive(Message)]
pub(crate) struct Sprung {
    pub planter: EntityReference,
    pub victim: EntityReference,
    pub skill: &'static RefSkillData,
    /// The victim is the first one that the skill names.
    pub first: bool,
}

/// A trap or a field that lies on the ground.
#[derive(Component)]
pub(crate) struct GroundSkill {
    pub skill: &'static RefSkillData,
    planter: EntityReference,
    plan: Plan,
    left_ms: u32,
    /// Until the next step of a field.
    wait_ms: u32,
}

fn plant(
    mut casts: MessageReader<Plant>,
    places: Query<&Position>,
    old: Query<(Entity, &GroundSkill)>,
    mut ids: ResMut<EntityIdPool>,
    mut cmd: Commands,
) {
    for cast in casts.read() {
        let (Some(plan), Ok(place)) = (Plan::of(cast.skill), places.get(cast.planter.0)) else { continue };
        let Some(unique_id) = ids.request_id() else { continue };
        // A planter keeps one of each kind. The last numbers of `lnks` are 1 on every rank.
        for (entity, other) in &old {
            if other.planter.0 == cast.planter.0 && other.skill.group == cast.skill.group {
                cmd.entity(entity).try_despawn();
            }
        }
        let (lasts_ms, wait_ms, level) = match plan {
            Plan::Trap { lasts_ms, level, .. } => (lasts_ms, 0, Some(level)),
            Plan::Field { lasts_ms, every_ms, .. } => (lasts_ms, every_ms, None),
        };
        let mut object = cmd.spawn((
            GroundSkill { skill: cast.skill, planter: cast.planter, plan, left_ms: lasts_ms, wait_ms },
            GameEntity { ref_id: SKILL_OBJECT_REF, unique_id },
            *place,
        ));
        if let Some(level) = level {
            object.insert(Hidden::trap(level, cast.planter.0));
        }
    }
}

type Bodies<'w, 's> = Query<'w, 's,
    (
        &'static GameEntity,
        &'static Position,
        &'static Health,
        &'static mut ActiveStatusEffects,
        Option<&'static Monster>,
        Option<&'static Leveled>,
        Option<&'static StatPoints>,
        Option<&'static MasteryKnowledge>,
        Option<&'static PlayerInventory>,
    ),
    (Or<(With<Monster>, With<Player>)>, Without<Dead>, Without<Recovery>),
>;

/// The enemies of the planter in this circle, the nearest first.
fn enemies(planter: Entity, center: &Position, circle: Circle, prey: Option<&[u32]>, bodies: &Bodies, everybody: &[Entity], fighters: &Fighters, nav: &Navmesh) -> Vec<Entity> {
    if is_town(center.location().region()) {
        return Vec::new();
    }
    let mut near: Vec<_> = everybody.iter().filter_map(|&entity| {
        let (identity, place, health, _, monster, ..) = bodies.get(entity).ok()?;
        let distance = center.distance_to(place);
        let kind = if monster.is_some() { MONSTERS } else { PLAYERS };
        (entity != planter
            && prey.is_none_or(|prey| prey.contains(&identity.ref_id))
            && circle.kinds & kind != 0
            && place.copy_number() == center.copy_number()
            && distance <= circle.radius.powi(2)
            && !health.is_dead()
            && !is_town(place.location().region())
            && (if monster.is_some() { !fighters.spares(planter, entity) } else { fighters.splash_allowed(planter, entity) })
            && nav.clear_segment(center, place, |_| true))
        .then_some((distance, identity.unique_id, entity))
    }).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    near.into_iter().take(circle.limit).map(|(.., entity)| entity).collect()
}

#[allow(clippy::too_many_arguments)]
fn run(
    time: Res<Time>,
    mut objects: Query<(Entity, &Position, &mut GroundSkill)>,
    mut bodies: Bodies,
    everybody: Query<Entity, (Or<(With<Monster>, With<Player>)>, Without<Dead>, Without<Recovery>)>,
    fighters: Fighters,
    nav: Res<Navmesh>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
    mut damage: MessageWriter<DamageReceiveEvent>,
    mut sprung: MessageWriter<Sprung>,
    mut cmd: Commands,
) {
    if objects.is_empty() {
        return;
    }
    let dt = time.delta().as_millis().min(u32::MAX.into()) as u32;
    let everybody: Vec<_> = everybody.iter().collect();
    for (entity, center, mut object) in &mut objects {
        let (planter, skill, plan) = (object.planter, object.skill, object.plan);
        object.left_ms = object.left_ms.saturating_sub(dt);
        // Whoever planted it must still be the same, alive and near enough.
        let kept = object.left_ms > 0 && bodies.get(planter.0).is_ok_and(|(identity, place, health, ..)| {
            let leash = match plan {
                Plan::Trap { leash, .. } => leash,
                Plan::Field { .. } => f32::INFINITY,
            };
            *identity == planter.1 && !health.is_dead() && place.copy_number() == center.copy_number()
                && center.distance_to(place) <= leash.powi(2)
        });
        if !kept {
            cmd.entity(entity).try_despawn();
            continue;
        }
        let victims = match plan {
            Plan::Trap { step, blast, .. } => {
                let prey = prey(skill);
                let caught = enemies(planter.0, center, step, prey, &bodies, &everybody, &fighters, &nav);
                let Some(&first) = caught.first() else { continue };
                cmd.entity(entity).try_despawn();
                if let Some(prey) = prey {
                    if let Ok((identity, ..)) = bodies.get(first) {
                        let victim = EntityReference(first, *identity);
                        sprung.write(Sprung { planter, victim, skill, first: prey.first() == Some(&identity.ref_id) });
                    }
                    continue;
                }
                enemies(planter.0, center, blast, None, &bodies, &everybody, &fighters, &nav)
            },
            Plan::Field { around, every_ms, .. } => {
                if object.wait_ms > dt {
                    object.wait_ms -= dt;
                    continue;
                }
                object.wait_ms = every_ms;
                enemies(planter.0, center, around, None, &bodies, &everybody, &fighters, &nav)
            },
        };
        let instance = ids.next();
        let extra = bodies.get(planter.0).map_or_else(|_| default(), |row| Extra::of(row.3, skill));
        for (nth, victim) in victims.into_iter().enumerate() {
            let Ok((caster, target)) = bodies.get(planter.0).and_then(|caster| Ok((caster, bodies.get(victim)?))) else { continue };
            let reference = EntityReference(victim, *target.0);
            let event = if let Plan::Trap { blast, .. } = plan {
                let percent = if nth == 0 { 100 } else { 100 - blast.loss };
                let mut hit = trap_hit(
                    skill,
                    (caster.0, caster.8, caster.5, caster.6, caster.7, caster.3),
                    (target.0, target.4, target.5, target.6, target.8, target.7, target.3),
                );
                hit.amount = (u64::from(hit.amount) * u64::from(percent) / 100) as u32;
                DamageReceiveEvent {
                    primary: reference,
                    source: planter,
                    target: reference,
                    attack: SkillDefinition { origin: DamageOrigin::Effect, skill, instance, prepared: false },
                    hits: vec![hit],
                    threat_pct: 100,
                }
            } else {
                debuff_threat(planter, reference, skill, instance)
            };
            let blocked = event.hits.first().is_some_and(|hit| hit.is_blocked);
            damage.write(event);
            if let Ok((identity, _, health, mut status, monster, ..)) = bodies.get_mut(victim) {
                if !blocked {
                    afflict(skill, planter, (victim, identity.unique_id), monster.is_none(), health.max_health, extra, &mut status, &ids, &collector);
                }
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Plant>().add_message::<Sprung>().add_systems(
        Update,
        (plant, run).chain().after(super::action::handle_action).after(AgentSet::Transition).before(AgentSet::Execute),
    );
}

#[cfg(test)]
#[path = "ground_tests.rs"]
mod tests;
