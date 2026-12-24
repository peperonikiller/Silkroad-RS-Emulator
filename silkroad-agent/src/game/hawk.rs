use crate::{
    agent::{goal::GoalTracker, state::Dead},
    comp::{
        EntityReference, GameEntity, Health, inventory::PlayerInventory, monster::Monster, player::Player,
        pos::Position, status::ActiveStatusEffects, visibility::Visibility,
    },
    event::{DamageHitInstance, DamageReceiveEvent, SkillDefinition},
    ext::{ActionIdCounter, Navmesh},
    world::{WorldData, monster_data::is_town},
};
use bevy::prelude::*;
use silkroad_data::skilldata::SkillParam;
use silkroad_definitions::type_id::{ObjectEquippable, ObjectItem, ObjectType, ObjectWeaponType};
use silkroad_game_base::{AttackSkill, EquipmentSlot, Item};
use std::{collections::HashMap, time::Duration};

pub(super) fn bow(inv: &PlayerInventory) -> Option<&Item> {
    inv.get_equipment_item(EquipmentSlot::Weapon).filter(|w| !w.broken()).filter(|w| {
        matches!(
            ObjectType::from_type_id(&w.reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Weapon(
                ObjectWeaponType::Bow
            ))))
        )
    })
}
pub(crate) fn strike(
    players: Query<
        (
            Entity,
            &GameEntity,
            &Position,
            &Health,
            &GoalTracker,
            &ActiveStatusEffects,
            &Visibility,
            &PlayerInventory,
        ),
        (With<Player>, Without<Dead>, Without<super::recovery::Recovery>),
    >,
    enemies: Query<
        (&GameEntity, &Position, &Health, Has<Monster>),
        (Or<(With<Monster>, With<Player>)>, Without<Dead>, Without<super::recovery::Recovery>),
    >,
    fighters: super::free_pvp::Fighters,
    mut clocks: Local<HashMap<Entity, (u32, Duration)>>,
    time: Res<Time>,
    nav: Res<Navmesh>,
    ids: Res<ActionIdCounter>,
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    clocks.retain(|e, _| players.contains(*e));
    for (e, id, from, hp, goal, status, visible, inv) in &players {
        let Some(weapon) = bow(inv) else {
            clocks.remove(&e);
            continue;
        };
        let Some((skill, token, ms, amount)) = status.buffs.iter().rev().find_map(|buff| {
            let skill = WorldData::skills().find_id(buff.skill_id)?;
            skill.params.iter().find_map(|p| match *p {
                SkillParam::SummonBird {
                    interval_ms, damage, ..
                } if interval_ms > 0 && damage > 0 => Some((skill, buff.token, interval_ms, damage)),
                _ => None,
            })
        }) else {
            clocks.remove(&e);
            continue;
        };
        let now = time.elapsed();
        let delay = Duration::from_millis(ms.into());
        let next = clocks.entry(e).or_insert((token, now + delay));
        if next.0 != token {
            *next = (token, now + delay);
        }
        if now < next.1 || hp.is_dead() || status.is_action_blocked() {
            continue;
        }
        let Some(t) = goal.attack_target() else { continue };
        let Ok((obj, to, enemy_hp, mob)) = enemies.get(t) else {
            continue;
        };
        let target = EntityReference(t, *obj);
        if enemy_hp.is_dead()
            || (!mob && !fighters.allowed(e, t))
            || !visible.entities_in_radius.contains(&target)
            || is_town(from.location().region())
            || is_town(to.location().region())
            || from.distance_to(to) > AttackSkill::get_range_for_attack(skill, Some(weapon.reference)).powi(2)
            || !nav.clear_segment(from.location(), to.location(), |_| true)
        {
            continue;
        }
        next.1 = now + delay;
        damage.write(DamageReceiveEvent {
            pet: None,
            source: EntityReference(e, *id),
            target,
            primary: target,
            threat_pct: 100,
            attack: SkillDefinition {
                skill,
                instance: ids.next(),
                prepared: false,
                secondary_effect:true,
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
