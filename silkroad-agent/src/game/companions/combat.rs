//! What an attack pet does beside following: it fights the monster that its
//! owner names, earns experience and gets hungry. Monsters can strike back,
//! see `defence` and `health`.
use super::pet::{Kind, Pet, FULL_HUNGER};
use super::store;
use super::way::Step;
use super::world::{apart, beside, flat, Collector, Companions, LOST};
use super::*;
use crate::agent::state::Dead;
use crate::agent::system::companion_hits;
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::{Monster, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::{DamageOrigin, DamageReceiveEvent, EntityDeath, SkillDefinition};
use crate::ext::{ActionIdCounter, DbPool, Navmesh};
use crate::game::attack::Attack;
use crate::game::exp::calculate_exp_and_sp;
use crate::game::recovery::Recovery;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::{monster_data::is_town, EntityLookup, WorldData};
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::skilldata::RefSkillData;
use silkroad_data::DataEntry;
use silkroad_game_base::{AttackSkill, SpawningState};
use silkroad_protocol::mounts::CompanionResponse;
use std::time::Duration;

/// Local choice: a monster this far from the owner is out of reach.
const FIGHT_RANGE: f32 = 500.0;
/// Local choice: added to the range of the pet's skill.
pub(super) const SPARE_RANGE: f32 = 15.0;
/// Local choice: the shortest pause between two hits.
const SHORTEST_PAUSE: u64 = 1000;
/// Local choice: a full pet is hungry after 500 minutes in the world.
const HUNGER_PAUSE: Duration = Duration::from_secs(60);
const HUNGER_STEP: u32 = 20;

/// Skill errors that the client shows for a refused attack (00D998C0).
const WRONG_TARGET: u16 = 0x3006;
const TOO_FAR: u16 = 0x3007;

#[derive(Default)]
pub(super) struct Fight {
    pub prey: Option<EntityReference>,
    pub(super) engaged: Option<EntityReference>,
    next_hit: Duration,
    /// Experience and its source that wait until the pet may change.
    earned: Vec<(u64, u32)>,
    /// Time since the last step of hunger.
    since_meal: Duration,
}

type Prey<'a> = (&'a GameEntity, &'a Position, &'a Health, &'a Monster, Option<&'a ActiveStatusEffects>);

pub(super) fn fight(
    mut requests: MessageReader<PlayerInputEvent<CompanionRequest>>,
    mut companions: ResMut<Companions>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
    owners: Query<(Collector, &Visibility), (Without<Recovery>, Without<crate::game::arrival::Untouchable>)>,
    monsters: Query<Prey, (With<Monster>, Without<Dead>)>,
    clients: Query<&Client, Without<Recovery>>,
    (lookup, nav, ids, time): (Res<EntityLookup>, Res<Navmesh>, Res<ActionIdCounter>, Res<Time>),
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    for event in requests.read() {
        let (attack, follow) = (event.input.attack(), event.input.follow());
        if attack.is_none() && !follow {
            continue;
        }
        let uid = event.input.vehicle;
        // `fortress::siege` answers for its vehicles.
        #[cfg(feature = "riding-horses")]
        if rides.as_ref().is_some_and(|rides| rides.engine(event.player).is_some_and(|engine| engine.unique_id == uid)) {
            continue;
        }
        let Ok((owner, view)) = owners.get(event.player) else { continue };
        let shown = companions.shown_to_owner(event.player, uid);
        // `fellow::battle` answers for its pets.
        if shown.is_some() && companions.active(event.player, Kind::Fellow) == shown {
            continue;
        }
        let active = companions.get_mut(event.player, Kind::Attack).filter(|active| Some(active.pet) == shown);
        let Some(active) = active else {
            // Pickup pets follow anyway.
            if attack.is_some() {
                owner.client.send(refusal(uid, WRONG_TARGET));
            }
            continue;
        };
        let Some(prey) = attack else {
            active.fight.engaged = None;
            active.fight.prey = None;
            continue;
        };
        let hungry = owner.keeper.and_then(|keeper| keeper.get(active.pet)).is_none_or(|pet| pet.hunger == 0);
        let prey = lookup.get_entity_for_id(prey).and_then(|entity| {
            let (object, position, health, ..) = monsters.get(entity).ok()?;
            let reference = EntityReference(entity, *object);
            let allowed = object.unique_id == prey
                && !health.is_dead()
                && view.entities_in_radius.contains(&reference)
                && !is_town(position.location().region());
            allowed.then_some((reference, position))
        });
        let refused = match prey {
            None => Some(WRONG_TARGET),
            _ if hungry || owner.health.is_dead() || is_town(owner.position.location().region()) => Some(WRONG_TARGET),
            Some((_, place)) if apart(place, owner.position) > FIGHT_RANGE => Some(TOO_FAR),
            _ => None,
        };
        match refused {
            Some(reason) => owner.client.send(refusal(uid, reason)),
            None => active.fight.prey = prey.map(|(reference, _)| reference),
        }
    }

    let (pets, searches) = companions.with_searches(Kind::Attack);
    for (&(entity, _), active) in pets {
        let Some(prey) = active.fight.prey else { continue };
        let Ok((owner, view)) = owners.get(entity) else {
            active.fight.engaged = None;
            active.fight.prey = None;
            continue;
        };
        let place = owner.position;
        let hungry = owner.keeper.and_then(|keeper| keeper.get(active.pet)).is_none_or(|pet| pet.hunger == 0);
        let target = monsters.get(prey.0).ok().filter(|(object, position, health, ..)| {
            **object == prey.1
                && !health.is_dead()
                && view.entities_in_radius.contains(&prey)
                && !is_town(position.location().region())
                && !is_town(active.position.location().region())
                && apart(position, place) <= LOST
        });
        let Some((object, position, _, monster, status)) = target.filter(|_| {
            !active.ending && !hungry && !owner.health.is_dead() && !is_town(place.location().region())
        }) else {
            active.fight.engaged = None;
            active.fight.prey = None;
            continue;
        };
        if active.hidden || active.lost || active.body.stunned() {
            continue;
        }
        let Some(skill) = Attack::find_attack_for_monster(active.object) else {
            active.fight.engaged = None;
            active.fight.prey = None;
            continue;
        };
        let reach = AttackSkill::get_range_for_attack(skill, None) + SPARE_RANGE;
        let near = apart(position, &active.position) <= reach;
        if !near || !nav.clear_segment(&active.position, position, |_| true) {
            if active.in_dungeon() {
                if !active.body.rooted() {
                    match active.approach(&nav, position.position(), reach / 2.0, reach, time.elapsed(), searches) {
                        Step::Go(message) => {
                            for client in active.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
                                client.send(message.clone());
                            }
                        },
                        Step::Stay => {},
                        Step::NoWay => (active.fight.prey, active.fight.engaged) = (None, None),
                    }
                }
            } else if near {
                // It stands behind something.
                active.fight.engaged = None;
                active.fight.prey = None;
            } else if !active.body.rooted() && active.destination.is_none_or(|old| flat(old, position.position()) > reach) {
                let goal = beside(position.position(), active.position.position(), reach / 2.0);
                let message = active.head_to(goal);
                for client in active.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
                    client.send(message.clone());
                }
            }
            continue;
        }
        if time.elapsed() < active.fight.next_hit {
            continue;
        }
        active.fight.next_hit = time.elapsed() + pause(skill);
        let (hits, threat_pct) = companion_hits(&active.object, skill, object, monster, status);
        if hits.iter().any(|hit| !hit.is_blocked && hit.amount > 0) {
            active.fight.engaged = Some(prey);
        }
        damage.write(DamageReceiveEvent {
            primary: prey,
            source: EntityReference(entity, active.owner),
            target: prey,
            attack: SkillDefinition { origin: DamageOrigin::Companion(active.object.unique_id), skill, instance: ids.next(), prepared: false },
            hits,
            threat_pct,
        });
    }
}

fn refusal(vehicle: u32, reason: u16) -> CompanionResponse {
    CompanionResponse::Failure { operation: COMPANION_ATTACK, reason, vehicle, item: None }
}

pub(in crate::game) fn pause(skill: &RefSkillData) -> Duration {
    let timings = &skill.timings;
    let swing = u64::from(timings.cast_time) + timings.duration.max(0) as u64;
    let wait = u64::from(timings.cooldown.max(timings.next_delay));
    Duration::from_millis(swing.max(wait).max(SHORTEST_PAUSE))
}

/// Experience from the owner and pet together, and hunger.
pub(super) fn grow(
    mut deaths: MessageReader<EntityDeath>,
    mut companions: ResMut<Companions>,
    mut owners: Query<Collector, Without<Recovery>>,
    receivers: Query<(&DamageReceiver, &Position, Option<&SpawnedBy>), With<Monster>>,
    (settings, time): (Res<GameConfig>, Res<Time>),
    (mut writes, tasks, pool): (ResMut<ProgressionWrites>, Res<TaskCreator>, Res<DbPool>),
) {
    for death in deaths.read() {
        let Ok((damage, position, origin)) = receivers.get(death.died.0) else { continue };
        let total = damage.total_damage();
        if total == 0 || !SpawnedBy::pays(origin) {
            continue;
        }
        let Some(monster) = WorldData::characters().find_id(death.died.1.ref_id) else { continue };
        for (&(entity, _), active) in companions.of_kind(Kind::Attack) {
            // handle_damage credits actual HP removed by either attacker to
            // the owner. Counting predicted pet hits again would double pay.
            let dealt = damage.total_damage_of(active.owner.unique_id);
            if dealt == 0 || active.hidden || active.ending || !active.viewers.contains(&entity) {
                continue;
            }
            let Ok(owner) = owners.get(entity) else { continue };
            if owner.health.is_dead() || owner.player.character.state != SpawningState::Finished
                || apart(position, owner.position) > LOST
            {
                continue;
            }
            let Some(pet) = owner.keeper.and_then(|keeper| keeper.get(active.pet)) else { continue };
            if pet.hunger == 0 {
                continue;
            }
            let level = pet.model.level;
            let share = dealt as f32 / total as f32;
            let rate = settings.drop.experience;
            let (experience, _) = calculate_exp_and_sp(monster, level, level, 1.0, share, 1.0, rate, rate);
            active.fight.earned.push((experience, death.died.1.unique_id));
        }
    }
    for (&(entity, _), active) in companions.of_kind(Kind::Attack) {
        let Ok(mut owner) = owners.get_mut(entity) else { continue };
        if active.hidden || active.ending || owner.player.character.state != SpawningState::Finished {
            continue;
        }
        // The client must know the pet, and no other change may be on its way.
        let known = active.viewers.contains(&entity) && !active.lost;
        let Some(keeper) = owner.keeper.as_deref_mut().filter(|keeper| known && !keeper.locked) else { continue };
        let Some(pet) = keeper.get_mut(active.pet) else { continue };
        let mut changes = Vec::new();
        active.fight.since_meal += time.delta();
        if active.fight.since_meal >= HUNGER_PAUSE {
            active.fight.since_meal = Duration::ZERO;
            if pet.hunger > 0 {
                pet.hunger = pet.hunger.saturating_sub(HUNGER_STEP);
                changes.push(CompanionChange::Hunger(pet.hunger));
            }
        }
        let level = pet.model.level;
        for (experience, source) in active.fight.earned.drain(..) {
            let amount = pet.earn(experience, |model| next_step(model, settings.max_level));
            // The client stops on a gain of zero.
            if amount > 0 {
                changes.push(CompanionChange::Experience { amount: amount as i64, source });
            }
        }
        if changes.is_empty() {
            continue;
        }
        for change in changes {
            owner.client.send(CompanionUpdate { companion: active.object.unique_id, change });
        }
        if pet.model.level != level {
            // Every level is another model, so everybody has to see it again.
            active.object.ref_id = pet.model.ref_id();
            pet.hp = pet.model.hp.max(1);
            active.lost = true;
        }
        store::save(&mut writes, &tasks, &pool, owner.player, pet);
    }
}

/// Experience up to the next level, and the model of that level if there is one.
fn next_step(model: &RefCharacterData, cap: u8) -> Option<(u64, Option<&'static RefCharacterData>)> {
    let needed = WorldData::levels().get_exp_for_level(model.level).filter(|&needed| needed > 0)?;
    let next = next_model(model).filter(|next| next.level <= cap);
    Some((needed, next))
}

/// `COS_P_WOLF_007` is followed by `COS_P_WOLF_008`.
pub(super) fn next_model(model: &RefCharacterData) -> Option<&'static RefCharacterData> {
    let (family, _) = model.common.id.rsplit_once('_')?;
    let level = model.level.checked_add(1)?;
    WorldData::characters()
        .find_code(&format!("{family}_{level:03}"))
        .filter(|next| next.common.service && next.level == level && Kind::of_model(next) == Some(Kind::Attack))
}

impl Pet {
    /// Add experience the way the client does. Returns how much was added. At
    /// the last level it stays one below the limit.
    pub(super) fn earn(
        &mut self, experience: u64, step: impl Fn(&RefCharacterData) -> Option<(u64, Option<&'static RefCharacterData>)>,
    ) -> u64 {
        let mut left = experience;
        while left > 0 {
            let Some((needed, next)) = step(self.model) else { break };
            let missing = needed.saturating_sub(self.experience);
            match next {
                Some(next) if left >= missing => {
                    left -= missing;
                    self.experience = 0;
                    self.model = next;
                },
                Some(_) => {
                    self.experience += left;
                    left = 0;
                },
                None => {
                    let added = left.min(missing.saturating_sub(1));
                    self.experience += added;
                    left -= added;
                    break;
                },
            }
        }
        experience - left
    }

    /// Food gives a part of a full stomach. None if the pet cannot eat more.
    pub(super) fn feed(&mut self, percent: u32) -> Option<()> {
        // The client counts 99 percent and more as full.
        (self.hunger < FULL_HUNGER / 100 * 99).then(|| {
            self.hunger = (self.hunger + FULL_HUNGER / 100 * percent.min(100)).min(FULL_HUNGER);
        })
    }
}
