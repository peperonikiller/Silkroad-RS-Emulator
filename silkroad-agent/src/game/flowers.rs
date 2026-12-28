//! The five flowers that a scroll plants. Each one is an aura of ten minutes
//! around the flower: `efr` with origin 3, 20 metres. See docs/systems/flowers.md.
use super::{
    action::{apply_buff, debuff_threat},
    contest::{ContestKind, Contests},
    party::Parties,
    recovery::Recovery,
    revival::Restore,
    status::{build_skill_buff, extract_skill_debuffs, roll_states},
};
use crate::{
    agent::{state::Dead, AgentSet},
    comp::{monster::Monster, player::Player, pos::Position, status::ActiveStatusEffects, Despawn, EntityReference, GameEntity, Health, Mana},
    event::DamageReceiveEvent,
    ext::ActionIdCounter,
    sync::{SynchronizationCollector, Update as Sync},
};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::Region;
use silkroad_protocol::world::SingleBuffRemoved;
use std::collections::HashMap;

/// How often a flower without its own interval looks around.
const LOOK_MS: u32 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Circle {
    radius: f32,
    limit: usize,
    /// For the party of the planter and not for monsters.
    party: bool,
}

fn circle(skill: &RefSkillData) -> Option<Circle> {
    skill.params.iter().find_map(|param| match *param {
        SkillParam::AOE { origin: 3, area_size, unknown_type, val2, .. } if area_size > 0 => {
            Some(Circle { radius: area_size.into(), limit: unknown_type.max(1).into(), party: u32::from(val2) & 4 != 0 })
        },
        _ => None,
    })
}

/// The flower helps the party of its planter. Everybody in reach gets the icon.
pub(super) fn helps(skill: &RefSkillData) -> bool {
    circle(skill).is_some_and(|circle| circle.party)
}

/// "Cannot be used in the fortress war, Secret Tomb, Temple of Destruction, and
/// in towns" (text of the scrolls). `Wars::rages_at` answers for the war.
pub(super) fn forbidden(region: Region) -> bool {
    crate::world::monster_data::is_town(region) || matches!(region.id(), 0x800A..=0x8010 | 0x801B | 0x801C)
}

/// On the flower itself.
#[derive(Component)]
pub(crate) struct Flower {
    skill: &'static RefSkillData,
    /// The runtime number of a player changes with a new sign-in. This does not.
    character: u32,
    /// A flag of the fortress war helps one side of it, by fortress and side.
    side: Option<(u64, u64)>,
    wait_ms: u32,
}

impl Flower {
    pub(super) fn new(skill: &'static RefSkillData, character: u32) -> Self {
        Self { skill, character, side: None, wait_ms: 0 }
    }

    pub(super) fn flag(skill: &'static RefSkillData, fortress: u32, side: u64) -> Self {
        Self { skill, character: 0, side: Some((fortress.into(), side)), wait_ms: 0 }
    }
}

/// Which flower gave whom which buff, by its token.
#[derive(Resource, Default)]
pub(super) struct Gifts(HashMap<(Entity, Entity), u32>);

type Members<'w, 's> = Query<'w, 's,
    (Entity, &'static GameEntity, &'static Player, &'static Position, &'static mut Health, Option<&'static mut Mana>, &'static mut ActiveStatusEffects, Has<Recovery>, Option<&'static Contests>),
    (Without<Monster>, Without<Dead>),
>;
type Monsters<'w, 's> = Query<'w, 's,
    (Entity, &'static GameEntity, &'static Position, &'static mut ActiveStatusEffects),
    (With<Monster>, Without<Flower>, Without<Dead>),
>;

fn near(center: &Position, place: &Position, circle: Circle) -> Option<f32> {
    let distance = center.distance_to(place);
    (center.copy_number() == place.copy_number() && distance <= circle.radius.powi(2)).then_some(distance)
}

fn nearest(mut found: Vec<(f32, Entity)>, limit: usize) -> impl Iterator<Item = Entity> {
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    found.into_iter().take(limit).map(|(_, entity)| entity)
}

pub(super) fn restore(health: &mut Health, mana: Option<&mut Mana>, skill: &RefSkillData, status: &ActiveStatusEffects) {
    let Some((hp, hp_pct, mp, mp_pct)) = skill.params.iter().find_map(|param| match *param {
        SkillParam::Heal { hp_abs, hp_percentage, mp_abs, mp_percentage } => Some((hp_abs, hp_percentage, mp_abs, mp_percentage)),
        _ => None,
    }) else {
        return;
    };
    if health.is_dead() {
        return;
    }
    let gain = Restore::points(hp, hp_pct, health.max_health);
    if gain > 0 && health.current_health < health.max_health {
        health.regenerate(super::toggles::heal_received(status, gain));
    }
    if let Some(mana) = mana {
        let gain = Restore::points(mp, mp_pct, mana.max_mana);
        if gain > 0 && mana.current_mana < mana.max_mana {
            mana.regenerate(gain);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn bloom(
    time: Res<Time>,
    mut flowers: Query<(Entity, &Position, &mut Flower, Option<&Despawn>), Without<Dead>>,
    mut members: Members,
    mut monsters: Monsters,
    parties: Res<Parties>,
    mut gifts: ResMut<Gifts>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
    mut threats: MessageWriter<DamageReceiveEvent>,
) {
    if flowers.is_empty() && gifts.0.is_empty() {
        return;
    }
    let dt = time.delta().as_millis().min(u32::MAX.into()) as u32;
    let mut kept = HashMap::new();
    for (flower, center, mut state, despawn) in &mut flowers {
        let skill = state.skill;
        let Some(circle) = circle(skill) else { continue };
        let step = skill.params.iter().find_map(|param| match *param {
            SkillParam::Interval(ms) if ms > 0 => Some(ms),
            _ => None,
        });
        let due = state.wait_ms <= dt;
        state.wait_ms = if due { step.unwrap_or(LOOK_MS) } else { state.wait_ms - dt };
        let planter = members.iter().find(|row| row.2.character.id == state.character).map(|row| (row.0, *row.1, *row.3));
        if circle.party || state.side.is_some() {
            let group = match (state.side, planter) {
                (Some((fortress, side)), _) => members
                    .iter()
                    .filter(|row| row.8.is_some_and(|sides| sides.side(ContestKind::Fortress, fortress) == Some(side)))
                    .map(|row| row.0)
                    .collect(),
                (None, Some((planter, ..))) => parties.members(planter).map_or_else(|| vec![planter], <[Entity]>::to_vec),
                (None, None) => continue,
            };
            let reached = group.iter().filter_map(|&member| {
                let row = members.get(member).ok()?;
                (!row.4.is_dead() && !row.7).then_some(())?;
                Some((near(center, row.3, circle)?, member))
            }).collect();
            for member in nearest(reached, circle.limit) {
                let Ok((_, identity, _, _, mut health, mut mana, mut status, ..)) = members.get_mut(member) else { continue };
                if let Some(&token) = gifts.0.get(&(flower, member)) {
                    // Whoever cancelled the buff does not get it again before leaving.
                    kept.insert((flower, member), token);
                } else if !status.buffs.iter().any(|buff| buff.skill_id == skill.ref_id) {
                    let token = match ids.next() { 0 => ids.next(), token => token };
                    let mut buff = build_skill_buff(skill, token, health.max_health, mana.as_ref().map_or(0, |mana| mana.max_mana));
                    if let Some(despawn) = despawn {
                        buff.remaining_ms = despawn.0.remaining().as_millis().clamp(1, u32::MAX.into()) as u32;
                    }
                    apply_buff(member, identity.unique_id, &mut status, buff, &collector);
                    kept.insert((flower, member), token);
                }
                // With two flowers of one kind only the one that gave the buff heals.
                if due && kept.get(&(flower, member)).is_some_and(|token| status.buffs.iter().any(|buff| buff.token == *token)) {
                    restore(&mut health, mana.as_deref_mut(), skill, &status);
                }
            }
        } else if due {
            let reached = monsters.iter().filter_map(|(monster, _, place, _)| Some((near(center, place, circle)?, monster))).collect();
            let instance = ids.next();
            for monster in nearest(reached, circle.limit) {
                let Ok((_, identity, _, mut status)) = monsters.get_mut(monster) else { continue };
                let mut states = extract_skill_debuffs(skill);
                // The data says ten minutes, but the text only "within the range".
                // It wears off soon after the monster leaves.
                for state in &mut states {
                    state.3 = state.3.min(step.unwrap_or(LOOK_MS) * 2);
                }
                let by = planter.map_or(0, |(_, planter, _)| planter.unique_id);
                roll_states(states, skill, by, &mut status);
                if let Some((planter, name, place)) = planter {
                    if near(center, &place, circle).is_some() && draws(skill) {
                        threats.write(debuff_threat(EntityReference(planter, name), EntityReference(monster, *identity), skill, instance));
                    }
                }
            }
        }
    }
    for (&(_, member), &token) in gifts.0.iter().filter(|(key, _)| !kept.contains_key(key)) {
        if let Ok((.., mut status, _, _)) = members.get_mut(member) {
            let before = status.buffs.len();
            status.buffs.retain(|buff| buff.token != token);
            if status.buffs.len() != before {
                collector.send_update(Sync::update_all(member, SingleBuffRemoved { count: 1, token }));
            }
        }
    }
    gifts.0 = kept;
}

/// The Evil Scented Flower (`taut`).
fn draws(skill: &RefSkillData) -> bool {
    skill.params.iter().any(|param| matches!(param, SkillParam::IncreaseTaunt { .. } | SkillParam::TantUnkn { .. }))
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Gifts>()
        .add_systems(Update, bloom.after(super::action::handle_action).after(AgentSet::Transition).before(AgentSet::Execute));
}

#[cfg(test)]
#[path = "flowers_tests.rs"]
mod tests;
