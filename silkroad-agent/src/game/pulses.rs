use super::revival::Restore;
use crate::{
    agent::state::Dead,
    comp::{EntityReference, GameEntity, Health, Mana, monster::Monster, player::Player, pos::Position},
    event::{DamageHitInstance, DamageReceiveEvent, SkillDefinition},
    world::monster_data::is_town,
};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use std::{collections::HashMap, time::Duration};

fn schedule(s: &RefSkillData) -> Option<(Duration, u32)> {
    let mut duration = 0;
    let mut step = 0;
    for p in &s.params {
        match *p {
            SkillParam::Duration(d) => duration = d,
            SkillParam::Interval(v) => step = v,
            _ => {},
        }
    }
    let n = duration.checked_div(step)?;
    (n > 0).then(|| (Duration::from_millis(step.into()), n))
}
/// Recovery Division: every step goes to the weakest member in this radius.
pub(super) fn seeks_weakest(skill: &RefSkillData) -> Option<u16> {
    schedule(skill)?;
    let seeks = skill.params.iter().any(|p| matches!(p, SkillParam::Extension { tag, .. } if tag == "eshp"));
    skill.params.iter().find_map(|p| match *p {
        SkillParam::AOE { area_size, .. } if seeks && area_size > 0 => Some(area_size),
        _ => None,
    })
}
pub(super) struct Cycle {
    step: Duration,
    ticks: u32,
    amount: Restore,
    skill: &'static RefSkillData,
}
impl Cycle {
    /// `healed` is the HP and MP of each step, with what the caster adds.
    pub fn new(skill: &'static RefSkillData, healed: (u32, u32)) -> Option<Self> {
        let (step, ticks) = schedule(skill)?;
        let amount = skill.params.iter().find_map(|p| match *p {
            SkillParam::Heal { hp_percentage, mp_percentage, .. } =>
                Some(Restore(healed.0, hp_percentage, healed.1, mp_percentage)),
            _ => None,
        })?;
        Some(Self { step, ticks, skill, amount })
    }
}
enum Effect {
    Heal(Restore, u32, u32, u32),
    Hit(EntityReference, EntityReference, DamageHitInstance, u64, u32),
}
struct Pulse {
    step: Duration,
    next: Duration,
    left: u32,
    skill: &'static RefSkillData,
    effect: Effect,
}
#[derive(Resource, Default)]
pub(super) struct Pulses(HashMap<(Entity, Entity, u32), Pulse>);
impl Pulses {
    /// `longer` is the percent of time that the passive of the warlock adds.
    pub fn damage(&mut self, now: Duration, d: &DamageReceiveEvent, longer: u32) {
        let skill = d.attack.skill;
        if !skill.id.starts_with("SKILL_EU_WARLOCK_") {
            return;
        }
        let Some((step, n)) = schedule(skill) else { return };
        let n = n.saturating_add(n.saturating_mul(longer) / 100);
        if n < 2 {
            return;
        }
        // Direct contact already delivered the first hit. Secondary ticks never replay cast packets.
        let Some(hit) = d.hits.first().filter(|h| !h.is_blocked && h.amount > 0) else {
            return;
        };
        let effect = Effect::Hit(d.source, d.target, *hit, d.threat_pct, d.attack.instance);
        self.0.insert(
            (d.source.0, d.target.0, skill.group),
            Pulse {
                step,
                next: now + step,
                left: n - 1,
                skill,
                effect,
            },
        );
    }
    pub fn heal(&mut self, source: Entity, target: Entity, scale: u32,
                token: u32, duration_ms: u32, c: &Cycle) {
        self.0.insert(
            (source, target, c.skill.group),
            Pulse {
                step: c.step,
                next: Duration::ZERO,
                left: c.ticks,
                skill: c.skill,
                effect: Effect::Heal(c.amount, scale, token, duration_ms),
            },
        );
    }
}
fn due(now: Duration, next: &mut Duration, step: Duration, left: &mut u32) -> u32 {
    let mut count = 0;
    while *left > 0 && now >= *next && count < 8 {
        *left -= 1;
        count += 1;
        *next += step;
    }
    count
}
pub(super) fn tick(
    mut pulses: ResMut<Pulses>,
    time: Res<Time>,
    mut q: Query<
        (
            &GameEntity,
            &mut Health,
            Option<&mut Mana>,
            &Position,
            Has<Player>,
            Has<Monster>,
            Option<&crate::comp::status::ActiveStatusEffects>,
        ),
        (Without<Dead>, Without<super::recovery::Recovery>),
    >,
    fighters: super::free_pvp::Fighters,
    (parties, nav): (Res<super::party::Parties>, Res<crate::ext::Navmesh>),
    mut out: MessageWriter<DamageReceiveEvent>,
) {
    let now = time.elapsed();
    pulses.0.retain(|&(source, target, _), p| {
        let Ok((sid, hp, _, from, true, _, _)) = q.get(source) else {
            return false;
        };
        if hp.is_dead() {
            return false;
        }
        let source_id = *sid;
        let town = is_town(from.location().region());
        let from_copy = from.copy_number();
        let Ok((id, mut hp, mut mp, to, player, mob, mut status)) = q.get_mut(target) else {
            return false;
        };
        if hp.is_dead() {
            return false;
        }
        match p.effect {
            Effect::Heal(Restore(h, hpct, m, mpct), scale, token, duration) => {
                // Run before buff expiry. A replacement from another caster or
                // a dispel invalidates this token even within the same group.
                let Some(active) = status.and_then(|s| s.buffs.iter().find(|b| b.token == token))
                    else { return false };
                let ticks = crossings(duration, active.remaining_ms,
                    time.delta().as_millis().min(u32::MAX as u128) as u32, p.step.as_millis() as u32)
                    .min(p.left);
                p.left -= ticks;
                if !player {
                    return false;
                }
                if ticks == 0 {
                    return p.left > 0;
                }
                if let Some(radius) = seeks_weakest(p.skill) {
                    let center = *to;
                    let group = parties.members(target).unwrap_or(std::slice::from_ref(&target));
                    let weakest = super::action::support::select_members(group, target, radius, 1, 0, true, |member| {
                        let (_, hp, _, place, true, ..) = q.get(member).ok()? else { return None };
                        (member == target || nav.clear_segment(&center, place, |_| true))
                            .then(|| (center.distance_to(place), hp.current_health, hp.max_health))
                    });
                    let Some(&(member, _)) = weakest.first() else { return p.left > 0 };
                    let Ok(row) = q.get_mut(member) else { return p.left > 0 };
                    (_, hp, mp, _, _, _, status) = row;
                }
                let gain = |flat, pct, max| {
                    ((u64::from(Restore::points(flat, pct, max)) * u64::from(scale) * u64::from(ticks)) / 100)
                        .min(max.into()) as u32
                };
                let add = gain(h, hpct, hp.max_health);
                if add > 0 && hp.current_health < hp.max_health {
                    hp.regenerate(status.map_or(add, |status| super::toggles::heal_received(status, add)));
                }
                if let Some(mp) = mp.as_mut() {
                    let add = gain(m, mpct, mp.max_mana);
                    if add > 0 && mp.current_mana < mp.max_mana {
                        mp.regenerate(add);
                    }
                }
            },
            Effect::Hit(src, dst, hit, threat_pct, instance) => {
                let ticks = due(now, &mut p.next, p.step, &mut p.left);
                if from_copy != to.copy_number() || !(mob || player && fighters.allowed(source, target)) || src.1 != source_id || dst.1 != *id || town || is_town(to.location().region()) {
                    return false;
                }
                for _ in 0..ticks {
                    out.write(DamageReceiveEvent {
                        source: src,
                        target: dst,
                        primary: dst,
                        attack: SkillDefinition {
                            skill: p.skill,
                            instance,
                            prepared: false,
                            origin: crate::event::DamageOrigin::Periodic,
                        },
                        hits: vec![hit],
                        threat_pct,
                    });
                }
            },
        }
        p.left > 0
    });
}
#[test]
fn delayed_frames_keep_cadence_and_stop_at_duration() {
    let step = Duration::from_secs(2);
    let mut next = step;
    let mut left = 6;
    for (secs, expected) in [(1, 0), (2, 1), (7, 2), (8, 1), (12, 2), (30, 0)] {
        assert_eq!(due(Duration::from_secs(secs), &mut next, step, &mut left), expected);
    }
}

fn crossings(duration: u32, remaining: u32, dt: u32, step: u32) -> u32 {
    if step == 0 {
        return 0;
    }
    duration.saturating_sub(remaining.saturating_sub(dt)) / step - duration.saturating_sub(remaining) / step
}
#[test]
fn aura_counts_last_tick_once() {
    assert_eq!(crossings(16000, 16000, 1999, 2000), 0);
    assert_eq!(crossings(16000, 14001, 16, 2000), 1);
    assert_eq!(crossings(16000, 14000, 16, 2000), 0);
    assert_eq!(crossings(16000, 5, 20, 2000), 1);
}
pub(super) fn auras(
    players: Query<
        (
            Entity,
            &GameEntity,
            &Position,
            &Health,
            &crate::comp::status::ActiveStatusEffects,
            &crate::comp::visibility::Visibility,
        ),
        (With<Player>, Without<Dead>, Without<super::recovery::Recovery>),
    >,
    victims: Query<
        (&GameEntity, &Position, &Health, Has<Monster>),
        (Or<(With<Monster>, With<Player>)>, Without<Dead>, Without<super::recovery::Recovery>),
    >,
    fighters: super::free_pvp::Fighters,
    mut index: Local<Option<HashMap<u32, &'static RefSkillData>>>,
    time: Res<Time>,
    nav: Res<crate::ext::Navmesh>,
    ids: Res<crate::ext::ActionIdCounter>,
    mut out: MessageWriter<DamageReceiveEvent>,
) {
    let skills = index.get_or_insert_with(|| {
        crate::world::WorldData::skills()
            .iter()
            .filter(|s| s.id.starts_with("SKILL_EU_WARLOCK_SOULA_CHAOS_"))
            .map(|s| (s.ref_id, s))
            .collect()
    });
    let dt = time.delta().as_millis().min(u32::MAX as u128) as u32;
    for (e, id, pos, hp, status, view) in &players {
        if hp.is_dead() || is_town(pos.location().region()) {
            continue;
        }
        for buff in &status.buffs {
            let Some(&skill) = skills.get(&buff.skill_id) else {
                continue;
            };
            let (mut duration, mut step, mut amount, mut radius, mut count, mut loss) = (0, 0, 0, 0, 0, 0);
            for p in &skill.params {
                match *p {
                    SkillParam::Duration(d) => duration = d,
                    SkillParam::Interval(n) => step = n,
                    SkillParam::FixedDamage(v) => amount = v,
                    SkillParam::AOE {
                        area_size,
                        unknown_type,
                        val1,
                        ..
                    } => {
                        radius = area_size;
                        count = unknown_type;
                        loss = val1.min(100);
                    },
                    _ => {},
                }
            }
            amount = amount.saturating_add(super::training::chaos(status, skill));
            if amount == 0 || crossings(duration, buff.remaining_ms, dt, step) == 0 {
                continue;
            }
            let mut targets = Vec::new();
            for &target in &view.entities_in_radius {
                let Ok((mid, to, life, mob)) = victims.get(target.0) else {
                    continue;
                };
                if if mob { fighters.spares(e, target.0) } else { !fighters.splash_allowed(e, target.0) } {
                    continue;
                }
                let d = pos.distance_to(to);
                if *mid == target.1
                    && !life.is_dead()
                    && d <= f32::from(radius).powi(2)
                    && !is_town(to.location().region())
                    && nav.clear_segment(pos, to, |_| true)
                {
                    targets.push((d, target));
                }
            }
            targets.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.1.unique_id.cmp(&b.1.1.unique_id)));
            for (i, (_, target)) in targets.into_iter().take(count.into()).enumerate() {
                let amount = if i == 0 {
                    amount
                } else {
                    amount.saturating_mul(100 - loss) / 100
                };
                out.write(DamageReceiveEvent {
                    source: EntityReference(e, *id),
                    target,
                    primary: target,
                    threat_pct: 100,
                    attack: SkillDefinition {
                        skill,
                        instance: ids.next(),
                        prepared: false,
                        origin: crate::event::DamageOrigin::Effect,
                    },
                    hits: vec![DamageHitInstance {
                        amount,
                        is_crit: false,
                        is_blocked: false,
                        is_knockdown: false,
                        is_knockback: false,
                    }],
                });
            }
        }
    }
}
