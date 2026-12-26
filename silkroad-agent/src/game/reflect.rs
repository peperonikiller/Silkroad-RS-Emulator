//! Damage return (`dmgr`): a two-handed sword passive, a warlock skill and a mirror item.
//! The client prints the four numbers as chance, physical part, magical part and radius.
use crate::comp::{monster::Monster, player::Player, pos::Position, status::ActiveStatusEffects, GameEntity, Health};
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::ext::ActionIdCounter;
use bevy::prelude::*;
use rand::RngExt;
use silkroad_game_base::Reflection;

/// Runs before the damage is applied, so that a returned hit can only follow a
/// hit that its victim survives. Returned damage is an effect: it shows no cast,
/// wears no equipment and is never returned again.
pub(super) fn reflect(
    mut hits: MessageReader<DamageReceiveEvent>,
    fighters: Query<
        (&GameEntity, &Position, &Health, &ActiveStatusEffects),
        (Or<(With<Player>, With<Monster>)>, Without<super::recovery::Recovery>),
    >,
    allowed: super::free_pvp::Fighters,
    ids: Res<ActionIdCounter>,
    mut cmd: Commands,
) {
    let mut rng = rand::rng();
    for event in hits.read() {
        // Drains heal their caster by what they take. They are left alone,
        // or the returned hit would heal its new source as well.
        if event.attack.origin != DamageOrigin::Direct || event.source.0 == event.target.0
            || event.attack.skill.directed_damage().is_some()
        {
            continue;
        }
        let (Ok((victim, here, health, status)), Ok((attacker, there, ..))) =
            (fighters.get(event.target.0), fighters.get(event.source.0)) else { continue };
        let magical = event.attack.skill.is_magical_attack();
        // Only what arrives goes back.
        let mut wall = status.buffs.iter().find_map(|buff| buff.origin.wall);
        let dealt: u32 = event.hits.iter().filter(|hit| !hit.is_blocked)
            .map(|hit| wall.as_mut().map_or(hit.amount, |wall| wall.hold(hit.amount, magical)))
            .map(|amount| status.after_absorption(amount, magical)).sum();
        if dealt == 0 || health.is_dead() || dealt >= health.current_health
            || *victim != event.target.1 || *attacker != event.source.1
            || !allowed.allowed(event.source.0, event.target.0)
        {
            continue;
        }
        let distance = here.distance_to(there);
        for reflection in status.buffs.iter().chain(&status.passives).filter_map(|buff| buff.mods.reflect) {
            let amount = returned(&reflection, dealt, magical, distance);
            if amount == 0 || rng.random_range(0..100) >= reflection.chance {
                continue;
            }
            cmd.write_message(DamageReceiveEvent {
                source: event.target,
                target: event.source,
                primary: event.source,
                attack: SkillDefinition {
                    origin: DamageOrigin::Effect,
                    skill: event.attack.skill,
                    instance: ids.next(),
                    prepared: false,
                },
                hits: vec![DamageHitInstance {
                    amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
                }],
                threat_pct: 100,
            });
        }
    }
}

fn returned(reflection: &Reflection, dealt: u32, magical: bool, distance_squared: f32) -> u32 {
    if distance_squared > (reflection.radius as f32).powi(2) {
        return 0;
    }
    let percent = if magical { reflection.magical } else { reflection.physical };
    (u64::from(dealt) * u64::from(percent) / 100).min(u32::MAX.into()) as u32
}
