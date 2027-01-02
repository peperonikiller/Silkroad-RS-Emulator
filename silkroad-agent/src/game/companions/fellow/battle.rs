//! What a fellow pet does in a fight: the orders of 70C5, the choice of its
//! next skill, attacks, buffs and heals. The attack values follow
//! `growth::stats`. Damage goes through `game::damage` like that of an attack pet.
use super::super::combat::SPARE_RANGE;
use super::super::pet::Pet;
use super::super::way::Step;
use super::super::world::{beside, flat, Companions, LOST};
use super::super::{store as pets, COMPANION_ATTACK};
use super::growth;
use super::skills::{self, Moment};
use super::rivals::Rivals;
use super::*;
use crate::agent::area::Area;
use crate::agent::state::Dead;
use crate::agent::system::hit_count;
use crate::comp::monster::Monster;
use crate::comp::player::Player;
use crate::comp::status::ActiveSkillBuff;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, Health, Mana};
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::ext::{ActionIdCounter, DbPool, Navmesh};
use crate::game::action::apply_buff;
use crate::game::recovery::Recovery;
use crate::game::status::{build_skill_buff, roll_and_apply_debuffs};
use crate::game::toggles::{heal_received, next_token};
use crate::persistence::ProgressionWrites;
use crate::sync::{SynchronizationCollector, Update as Told};
use crate::tasks::TaskCreator;
use crate::world::{monster_data::is_town, EntityLookup, WorldData};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use cgmath::Vector2;
use silkroad_data::skilldata::SkillParam;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_game_base::{
    calc_attack_parry_ratio, calc_ordinary_magical_damage, calc_ordinary_physical_damage, cursed_defense, AttackSkill,
    ComputedCombatStats, OrdinaryDamageInput, SpawningState, HIT_FLAG_CRITICAL, HIT_FLAG_NONE, HIT_FLAG_SKILL_FLAT_ADD,
};
use silkroad_protocol::combat::{ActionType, PerformActionUpdate, SkillCastType};
use silkroad_protocol::mounts::{CompanionRequest, COMPANION_FOLLOW};
use silkroad_protocol::world::SingleBuffRemoved;

/// Local choice: a monster this far from the owner is out of reach.
const FIGHT_RANGE: f32 = 500.0;
/// Local choice: how often the pet thinks about buffs. The chance of a skill
/// counts once each time.
const LOOK: Duration = Duration::from_secs(1);

/// Skill errors that the client shows for operation 2, see `combat`.
const WRONG_TARGET: u16 = 0x3006;
const TARGET_TOO_FAR: u16 = 0x3007;

#[derive(QueryData)]
#[query_data(mutable)]
pub(super) struct Master {
    client: &'static Client,
    player: &'static Player,
    object: &'static GameEntity,
    position: &'static Position,
    health: &'static mut Health,
    mana: &'static mut Mana,
    status: &'static mut ActiveStatusEffects,
    view: &'static Visibility,
    keeper: &'static mut PetKeeper,
}

type Prey<'a> = (&'a GameEntity, &'a Position, &'a Health, &'a Monster, Option<&'a mut ActiveStatusEffects>);
type Monsters<'w, 's> = Query<'w, 's, (Entity, Prey<'static>), (With<Monster>, Without<Dead>, Without<Player>)>;

#[derive(SystemParam)]
pub(super) struct Tools<'w> {
    settings: Res<'w, GameConfig>,
    nav: Res<'w, Navmesh>,
    ids: Res<'w, ActionIdCounter>,
    time: Res<'w, Time>,
    collector: Res<'w, SynchronizationCollector>,
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

pub(super) fn refusal(operation: u8, vehicle: u32, reason: u16) -> CompanionResponse {
    CompanionResponse::Failure { operation, reason, vehicle, item: None }
}

/// A monster or a rival: identity, place, HP and full HP.
fn foe(owner: Entity, target: Entity, monsters: &Monsters, rivals: &Rivals) -> Option<(GameEntity, Position, (u32, u32))> {
    if let Ok((_, (object, place, health, ..))) = monsters.get(target) {
        return Some((*object, *place, (health.current_health, health.max_health)));
    }
    rivals.get(owner, target).map(|rival| (rival.object, rival.place, rival.health))
}

/// The monster or player that an order names, if the pet may attack it.
fn prey(
    owner: Entity, uid: u32, master: &MasterReadOnlyItem, lookup: &EntityLookup, monsters: &Monsters, rivals: &Rivals,
) -> Result<EntityReference, u16> {
    let entity = lookup.get_entity_for_id(uid).ok_or(WRONG_TARGET)?;
    let (object, place, (health, _)) = foe(owner, entity, monsters, rivals).ok_or(WRONG_TARGET)?;
    let place = &place;
    let reference = EntityReference(entity, object);
    let allowed = object.unique_id == uid && health > 0 && master.view.entities_in_radius.contains(&reference)
        && !is_town(place.location().region()) && !is_town(master.position.location().region());
    if !allowed {
        return Err(WRONG_TARGET);
    }
    if apart(place, master.position) > FIGHT_RANGE { Err(TARGET_TOO_FAR) } else { Ok(reference) }
}

pub(super) fn fight(
    mut requests: MessageReader<PlayerInputEvent<CompanionRequest>>,
    mut companions: ResMut<Companions>,
    mut masters: Query<Master, (With<Player>, Without<Recovery>, Without<crate::game::arrival::Untouchable>)>,
    mut monsters: Monsters,
    clients: Query<&Client, Without<Recovery>>,
    lookup: Res<EntityLookup>,
    rivals: Res<Rivals>,
    mut tools: Tools,
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    let now = tools.time.elapsed();
    let mut support = Vec::new();
    for event in requests.read() {
        let (operation, uid) = (event.input.operation, event.input.vehicle);
        if !matches!(operation, COMPANION_ATTACK | COMPANION_FOLLOW | COMPANION_SKILL) {
            continue;
        }
        let Ok(master) = masters.get(event.player) else { continue };
        let known = skills::shown_fellow(&companions, event.player, uid).is_some();
        let active = companions.get_mut(event.player, Kind::Fellow).filter(|_| known);
        let Some(active) = active else {
            // `combat` answers the other two for attack pets.
            if operation == COMPANION_SKILL {
                master.client.send(refusal(operation, uid, NO_ACTIVE_PET));
            }
            continue;
        };
        if operation == COMPANION_FOLLOW {
            (active.fight.prey, active.fight.engaged, active.fellow.order) = (None, None, None);
            continue;
        }
        let Some(pet) = master.keeper.get(active.pet) else { continue };
        let weak = pet.is_dead() || master.health.is_dead();
        if operation == COMPANION_ATTACK {
            let Some(target) = event.input.attack() else { continue };
            let starving = pet.fellow.as_ref().is_none_or(|fellow| fellow.satiety == 0);
            let target = prey(event.player, target, &master, &lookup, &monsters, &rivals).and_then(|prey| {
                if weak || starving || active.fellow.ridden { Err(WRONG_TARGET) } else { Ok(prey) }
            });
            match target {
                Ok(prey) => active.fight.prey = Some(prey),
                Err(reason) => master.client.send(refusal(operation, uid, reason)),
            }
            continue;
        }
        let Some((id, target)) = event.input.skill() else { continue };
        let result = match skills::known(pet, id) {
            // `change::recall` answers that one.
            Some((_, skill)) if change::is_recall(skill) => continue,
            Some((Some(_), skill)) => {
                if active.fellow.ridden {
                    Err(RIDDEN)
                } else if weak || active.body.stunned() || !active.fellow.is_ready(skill, now) {
                    Err(CANNOT_CONTROL)
                } else if !affordable(pet, skill) {
                    Err(TOO_HUNGRY)
                } else if skills::attacks(skill) {
                    prey(event.player, target, &master, &lookup, &monsters, &rivals)
                        .map(|prey| {
                            active.fight.prey = Some(prey);
                            active.fellow.order = Some(skill);
                        })
                        .map_err(|reason| if reason == TARGET_TOO_FAR { TOO_FAR } else { CANNOT_CONTROL })
                } else if active.fellow.busy_until > now || master.keeper.locked {
                    Err(CANNOT_CONTROL)
                } else if !in_reach(active, skill, master.position) {
                    Err(TOO_FAR)
                } else {
                    support.push((event.player, skill));
                    Ok(())
                }
            },
            _ => Err(CANNOT_FIND_SKILL),
        };
        master.client.send(match result {
            Ok(()) => CompanionResponse::Success { operation, vehicle: uid, item: None },
            Err(reason) => refusal(operation, uid, reason),
        });
    }

    // States on a player wait until no master is borrowed any more.
    let mut states = Vec::new();
    let (pets, searches) = companions.with_searches(Kind::Fellow);
    for (&(entity, _), active) in pets {
        let Ok(mut master) = masters.get_mut(entity) else {
            (active.fight.prey, active.fight.engaged, active.fellow.order) = (None, None, None);
            continue;
        };
        let present = !active.hidden && !active.ending && !active.lost && active.viewers.contains(&entity)
            && master.player.character.state == SpawningState::Finished;
        if !present {
            continue;
        }
        let uid = active.object.unique_id;
        let viewers = active.viewers.clone();
        let tell = |send: &dyn Fn(&Client)| viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()).for_each(send);
        for buff in active.fellow.status.tick_buffs(tools.time.delta().as_millis() as u32) {
            tell(&|client| client.send(SingleBuffRemoved { count: 1, token: buff.token }));
        }
        active.fellow.end_guard(entity, &mut master.status, &tools.collector);
        let locked = master.keeper.locked;
        let Some(pet) = master.keeper.get_mut(active.pet) else { continue };
        active.fellow.tell_values(master.client, uid, pet);
        let able = !locked && !pet.is_dead() && !active.fellow.ridden && !master.health.is_dead();
        let starving = pet.fellow.as_ref().is_none_or(|fellow| fellow.satiety == 0);
        let target = active.fight.prey.filter(|_| able && !starving).filter(|prey| {
            foe(entity, prey.0, &monsters, &rivals).is_some_and(|(object, place, (health, _))| {
                let place = &place;
                object == prey.1 && health > 0 && master.view.entities_in_radius.contains(prey)
                    && !is_town(place.location().region()) && !is_town(active.position.location().region())
                    && !is_town(master.position.location().region()) && apart(place, master.position) <= LOST
            })
        });
        // A change on its way to the database is no reason to give up.
        if target.is_none() && !locked {
            (active.fight.prey, active.fight.engaged, active.fellow.order) = (None, None, None);
        }
        if !able || starving || active.body.stunned() || now < active.fellow.busy_until {
            continue;
        }

        // Buffs and heals first, those of the owner before its own ideas.
        let target_hp = target.and_then(|prey| foe(entity, prey.0, &monsters, &rivals))
            .map(|(_, _, (health, full))| percent(health, full));
        let ordered = support.iter().find(|(player, _)| *player == entity).map(|&(_, skill)| skill);
        let chosen = ordered.or_else(|| {
            if now < active.fellow.next_look {
                return None;
            }
            active.fellow.next_look = now + LOOK;
            let moment = Moment {
                pet_hp: percent(pet.hp, pet.full_hp()),
                master_hp: percent(master.health.current_health, master.health.max_health),
                master_mp: percent(master.mana.current_mana, master.mana.max_mana),
                target_hp,
                pet: &active.fellow.status,
                master: &master.status,
            };
            let own = pet.fellow.as_ref()?;
            let switched = skills::all(pet).filter(|&(place, _)| own.uses_alone(place)).map(|(_, skill)| skill);
            let mut ready = switched.chain(skills::frenzy(pet)).filter(|skill| {
                !skills::attacks(skill) && active.fellow.is_ready(skill, now) && affordable(pet, skill)
                    && in_reach(active, skill, master.position) && skills::holds(skill, &moment)
            });
            ready.find(|skill| {
                let chance = skills::condition(skill).map_or(100, |rule| rule.chance);
                // The special skills write 1 there. They always work.
                rule_always(skill) || rand::rng().random_range(0..100) < chance
            })
        });
        if let Some(skill) = chosen {
            let instance = next_token(&tools.ids);
            let itself = skills::condition(skill).is_some_and(|rule| rule.for_itself());
            let bearer = if itself { uid } else { master.object.unique_id };
            let cast = PerformActionUpdate::Success {
                cast_type: SkillCastType::Buff, unknown: 0x30, skill_id: skill.ref_id, source: uid, instance,
                unknown_4: 0, target: bearer, unknown_5: 1, kind: ActionType::None,
            };
            tell(&|client| client.send(cast.clone()));
            if itself {
                let buff = buff(skill, next_token(&tools.ids), uid, (pet.full_hp(), 0));
                let added = buff.added(uid);
                for token in active.fellow.status.add_or_replace_buff(buff) {
                    tell(&|client| client.send(SingleBuffRemoved { count: 1, token }));
                }
                tell(&|client| client.send(added.clone()));
            } else {
                let object = *master.object;
                let (health, mana, status) = (&mut *master.health, &mut *master.mana, &mut *master.status);
                support_master(skill, uid, entity, Vitals { object, health, mana, status }, &mut active.fellow, &tools);
            }
            active.fellow.used(skill, now, pet, master.client, uid);
            continue;
        }

        let Some(prey) = target else { continue };
        let Some(skill) = attack_skill(active, pet, now, target_hp) else { continue };
        let Some((_, place, _)) = foe(entity, prey.0, &monsters, &rivals) else { continue };
        let place = &place;
        let reach = AttackSkill::get_range_for_attack(skill, None) + SPARE_RANGE;
        let near = apart(place, &active.position) <= reach;
        if !near || !tools.nav.clear_segment(&active.position, place, |_| true) {
            if active.in_dungeon() {
                if !active.body.rooted() {
                    match active.approach(&tools.nav, place.position(), reach / 2.0, reach, now, searches) {
                        Step::Go(message) => tell(&|client| client.send(message.clone())),
                        Step::Stay => {},
                        Step::NoWay => {
                            (active.fight.prey, active.fight.engaged, active.fellow.order) = (None, None, None);
                        },
                    }
                }
            } else if near {
                // It stands behind something.
                (active.fight.prey, active.fight.engaged, active.fellow.order) = (None, None, None);
            } else if !active.body.rooted() && active.destination.is_none_or(|old| flat(old, place.position()) > reach) {
                let message = active.head_to(beside(place.position(), active.position.position(), reach / 2.0));
                tell(&|client| client.send(message.clone()));
            }
            continue;
        }
        // The first target comes last: `game::damage` shows a skill once it has all of its hits.
        let mut targets = vec![(prey, *place, 100)];
        if let Some(area) = Area::from_params(&skill.params) {
            let flat_place = |place: &Position| { let at = place.position().0; Vector2::new(at.x, at.z) };
            let (from, first) = (flat_place(&active.position), flat_place(place));
            let mut others: Vec<_> = monsters.iter().filter_map(|(other, (object, at, health, ..))| {
                let reference = EntityReference(other, *object);
                let allowed = other != prey.0 && !health.is_dead() && master.view.entities_in_radius.contains(&reference)
                    && !is_town(at.location().region()) && apart(at, place).is_finite();
                let score = area.score(from, first, flat_place(at)).filter(|_| allowed)?;
                Some((score, (reference, *at, area.multiplier)))
            }).collect();
            others.extend(rivals.of(entity).filter_map(|(reference, rival)| {
                let at = &rival.place;
                let allowed = reference.0 != prey.0 && rival.splash && !is_town(at.location().region()) && apart(at, place).is_finite();
                let score = area.score(from, first, flat_place(at)).filter(|_| allowed)?;
                Some((score, (reference, *at, area.multiplier)))
            }));
            others.sort_by(|a, b| a.0.total_cmp(&b.0));
            targets.splice(0..0, others.into_iter().take(area.limit).map(|(_, other)| other));
        }
        let own = Side::of_fellow(pet, &growth::stats(pet, &active.fellow.status.aggregate_modifiers()));
        let instance = next_token(&tools.ids);
        let mut landed = false;
        for (reference, at, share) in targets {
            if !tools.nav.clear_segment(&active.position, &at, |_| true) {
                continue;
            }
            let mut found = monsters.get_mut(reference.0).ok();
            let other = match (&found, rivals.get(entity, reference.0)) {
                (Some((_, (object, _, _, monster, status))), _) => Side::of_monster(object, monster, status.as_deref()),
                (None, Some(rival)) => rival.side,
                (None, None) => continue,
            };
            let hits: Vec<_> = (0..hit_count(skill)).map(|_| {
                let mut hit = strike(&own, &other, skill, true);
                hit.amount = (u64::from(hit.amount) * u64::from(share) / 100) as u32;
                hit
            }).collect();
            if hits.iter().any(|hit| !hit.is_blocked && hit.amount > 0) {
                landed |= reference == prey;
                // The states count as those of the owner, like the damage.
                match found.as_mut() {
                    Some((_, (.., Some(status)))) => {
                        roll_and_apply_debuffs(skill, None, active.owner.unique_id, status);
                    },
                    Some(_) => {},
                    None => states.push((reference.0, skill, active.owner.unique_id)),
                }
            }
            damage.write(DamageReceiveEvent {
                primary: prey,
                source: EntityReference(entity, active.owner),
                target: reference,
                attack: SkillDefinition { origin: DamageOrigin::Companion(uid), skill, instance, prepared: false },
                hits,
                threat_pct: 100,
            });
        }
        if landed {
            active.fight.engaged = Some(prey);
        }
        if active.fellow.order.is_some_and(|order| order.ref_id == skill.ref_id) {
            active.fellow.order = None;
        }
        active.fellow.used(skill, now, pet, master.client, uid);
        if tools.settings.fellow_local_rates && gear::wear(uid, pet, true, Some(master.client)) {
            pets::save(&mut tools.writes, &tools.tasks, &tools.pool, master.player, pet);
        }
    }
    for (rival, skill, owner) in states {
        if let Ok(mut rival) = masters.get_mut(rival) {
            roll_and_apply_debuffs(skill, None, owner, &mut rival.status);
        }
    }
}

fn percent(now: u32, full: u32) -> u32 {
    (u64::from(now) * 100).div_ceil(u64::from(full.max(1))) as u32
}

fn rule_always(skill: &RefSkillData) -> bool {
    skills::condition(skill).is_some_and(|rule| rule.attribute == "hwan")
}

/// Buffs of a short range still reach a master whom the pet follows.
fn in_reach(active: &Active, skill: &RefSkillData, master: &Position) -> bool {
    apart(&active.position, master) <= f32::from(skill.range).max(FOLLOW_FROM) + SPARE_RANGE
}

/// The satiety of a skill is in the column for MP.
fn affordable(pet: &Pet, skill: &RefSkillData) -> bool {
    pet.fellow.as_ref().is_some_and(|fellow| fellow.satiety >= u32::from(skill.consumed_mp))
}

/// The order of the owner, then the highest skill that is ready, then the default attack.
fn attack_skill(active: &Active, pet: &Pet, now: Duration, target_hp: Option<u32>) -> Option<&'static RefSkillData> {
    let live = &active.fellow;
    if let Some(order) = live.order.filter(|order| live.is_ready(order, now) && affordable(pet, order)) {
        return Some(order);
    }
    let own = pet.fellow.as_ref()?;
    let empty = ActiveStatusEffects::default();
    let moment = Moment { pet_hp: 100, master_hp: 100, master_mp: 100, target_hp, pet: &empty, master: &empty };
    let attacks: Vec<_> = skills::all(pet).filter(|(_, skill)| skills::attacks(skill) && affordable(pet, skill)).collect();
    let ready = attacks.iter().filter(|(place, skill)| {
        *place != 0 && own.uses_alone(*place) && live.is_ready(skill, now) && skills::holds(skill, &moment)
    });
    ready.max_by_key(|(_, skill)| skill.mastery_level).or(attacks.iter().find(|(place, _)| *place == 0)).map(|&(_, skill)| skill)
}

struct Vitals<'a> {
    object: GameEntity,
    health: &'a mut Health,
    mana: &'a mut Mana,
    status: &'a mut ActiveStatusEffects,
}

/// A heal, or a buff on the master.
fn support_master(skill: &'static RefSkillData, uid: u32, entity: Entity, master: Vitals, live: &mut Live, tools: &Tools) {
    let heal = skill.params.iter().find_map(|param| match *param {
        SkillParam::Heal { hp_abs, hp_percentage, mp_abs, mp_percentage } => {
            let part = |whole: u32, percent: u8| (u64::from(whole) * u64::from(percent) / 100) as u32;
            Some((hp_abs + part(master.health.max_health, hp_percentage), mp_abs + part(master.mana.max_mana, mp_percentage)))
        },
        _ => None,
    });
    if let Some((hp, mp)) = heal {
        if hp > 0 {
            let hp = heal_received(master.status, hp);
            master.health.regenerate(hp);
        }
        if mp > 0 {
            master.mana.regenerate(mp);
        }
        return;
    }
    let token = next_token(&tools.ids);
    let limits = (master.health.max_health, master.mana.max_mana);
    let buff = buff(skill, token, uid, limits);
    apply_buff(entity, master.object.unique_id, master.status, buff, &tools.collector);
    // `lnks 17 ... lkdr mask percent hits`
    live.guard = skill.params.iter().find_map(|param| match param {
        SkillParam::Extension { tag, values } if tag == "lkdr" => match values[..] {
            [mask, percent, left, ..] => Some(Guard { token, magical: mask & 8 != 0, percent: percent.min(100), left }),
            _ => None,
        },
        _ => None,
    }).or(live.guard.take());
}

/// `build_skill_buff` with the effect that only fellow pets have.
fn buff(skill: &RefSkillData, token: u32, caster: u32, limits: (u32, u32)) -> ActiveSkillBuff {
    let mut buff = build_skill_buff(skill, token, limits.0, limits.1);
    buff.origin.caster = caster;
    for param in &skill.params {
        match param {
            // The help text calls it an increase in percent.
            SkillParam::Extension { tag, values } if tag == "apru" => {
                if let [physical, magical, ..] = values[..] {
                    buff.mods.phy_atk_pct += physical as f32;
                    buff.mods.mag_atk_pct += magical as f32;
                }
            },
            _ => {},
        }
    }
    buff
}

impl Live {
    fn is_ready(&self, skill: &RefSkillData, now: Duration) -> bool {
        self.ready.get(&skill.group).is_none_or(|&ready| ready <= now)
    }

    /// Cooldown, pause and satiety.
    fn used(&mut self, skill: &RefSkillData, now: Duration, pet: &mut Pet, client: &Client, uid: u32) {
        let timings = &skill.timings;
        let swing = u64::from(timings.cast_time) + timings.duration.max(0) as u64;
        self.busy_until = now + Duration::from_millis(swing.max(u64::from(timings.next_delay)));
        self.ready.insert(skill.group, now + Duration::from_millis(timings.cooldown.into()));
        let cost = u32::from(skill.consumed_mp);
        if let Some(fellow) = pet.fellow.as_mut().filter(|fellow| cost > 0 && unix_now() >= fellow.full_until) {
            fellow.satiety = fellow.satiety.saturating_sub(cost);
            self.unsaved = true;
            client.send(CompanionUpdate { companion: uid, change: CompanionChange::Hunger(fellow.satiety) });
        }
    }

    /// The part of a hit on the master that the pet takes.
    pub fn guarded(&mut self, amount: u32, magical: bool) -> u32 {
        let Some(guard) = self.guard.as_mut().filter(|guard| guard.left > 0 && guard.magical == magical) else { return 0 };
        guard.left -= 1;
        (u64::from(amount) * u64::from(guard.percent) / 100) as u32
    }

    /// The buff on the master and the guard end together.
    fn end_guard(&mut self, master: Entity, status: &mut ActiveStatusEffects, collector: &SynchronizationCollector) {
        let Some(guard) = &self.guard else { return };
        let (token, spent) = (guard.token, guard.left == 0);
        if !status.buffs.iter().any(|buff| buff.token == token) {
            self.guard = None;
        } else if spent && status.cancel_buff(token).is_some() {
            collector.send_update(Told::update_all(master, SingleBuffRemoved { count: 1, token }));
            self.guard = None;
        }
    }
}

/// One side of a blow. Pairs hold the physical and the magical value.
#[derive(Clone, Copy)]
pub(super) struct Side {
    level: u8,
    /// Lowest and highest.
    attack: [[f32; 2]; 2],
    hit: f32,
    critical: f32,
    defense: [f32; 2],
    absorption: [f32; 2],
    parry: f32,
    block: f32,
    balance: f32,
    /// More damage while it suffers from some states.
    exposed: f32,
}

impl Side {
    fn of_fellow(pet: &Pet, stats: &ComputedCombatStats) -> Self {
        Self {
            level: pet.fellow.as_ref().map_or(1, |fellow| fellow.fighting_level(pet.model)),
            attack: [[stats.phy_atk_min, stats.phy_atk_max], [stats.mag_atk_min, stats.mag_atk_max]],
            hit: stats.hit_rate,
            critical: stats.crit_ratio,
            defense: [stats.phy_def, stats.mag_def],
            absorption: [stats.phy_abs, stats.mag_abs],
            parry: stats.parry_rate,
            block: stats.block_ratio,
            // Unknown for pets. A player's follows from the points that were spent.
            balance: 1.0,
            exposed: 0.0,
        }
    }

    /// The defence of a player, as in `agent::system::compute_combat_damage`. Nobody strikes with it.
    pub(super) fn of_player(level: u8, stats: Option<ComputedCombatStats>, status: Option<&ActiveStatusEffects>) -> Self {
        let plain = f32::from(level);
        let (defense, absorption, parry, block) = stats.map_or(
            ([10.0 + plain * 2.0; 2], [0.0; 2], 10.0 + plain, 0.0),
            |stats| ([stats.phy_def, stats.mag_def], [stats.phy_abs, stats.mag_abs], stats.parry_rate, stats.block_ratio),
        );
        let exposed = status.map_or(0.0, |status| status.aggregate_modifiers().damage_taken_pct);
        Self { level, attack: [[0.0; 2]; 2], hit: 0.0, critical: 0.0, defense, absorption, parry, block, balance: 1.0, exposed }
    }

    /// The same values as in `agent::system::compute_combat_damage`.
    fn of_monster(object: &GameEntity, monster: &Monster, status: Option<&ActiveStatusEffects>) -> Self {
        let model = WorldData::characters().find_id(object.ref_id);
        let level = model.map_or(1, |model| model.level);
        let (attack, defense) = match monster.rarity.kind() {
            EntityRarityType::Champion => (1.35, 1.15),
            EntityRarityType::Giant => (1.70, 1.25),
            EntityRarityType::Elite => (1.50, 1.20),
            EntityRarityType::Unique | EntityRarityType::Unique2 => (2.20, 1.45),
            _ => (1.0, 1.0),
        };
        let mods = status.map(ActiveStatusEffects::aggregate_modifiers).unwrap_or_default();
        let steps = f32::from(level);
        let or = |value: Option<f32>, other: f32| value.filter(|&value| value > 0.0).unwrap_or(other);
        let lowest = (12.0 + steps * 6.0 + steps * steps * 0.12) * attack;
        let strength = |percent: f32, flat: f32| [1.0, 1.25].map(|part| (lowest * part + flat) * (1.0 + percent / 100.0).max(0.1));
        let armor = |value: Option<f32>, flat: f32, percent: f32, curse: f32| {
            let whole = or(value, 6.0 + steps * 3.0) * defense + flat;
            cursed_defense((whole * (1.0 + percent / 100.0)).max(0.0), curse)
        };
        Self {
            level,
            attack: [strength(mods.phy_atk_pct, mods.phy_atk_flat), strength(mods.mag_atk_pct, mods.mag_atk_flat)],
            hit: ((or(model.map(|model| model.hit_rate), 10.0 + steps) + mods.hit_rate_flat)
                * (1.0 + mods.hit_rate_pct / 100.0).max(0.0)).max(1.0),
            critical: 3.0,
            defense: [
                armor(model.map(|model| model.phy_def), mods.phy_def_flat, mods.phy_def_pct, mods.phy_def_curse),
                armor(model.map(|model| model.mag_def), mods.mag_def_flat, mods.mag_def_pct, mods.mag_def_curse),
            ],
            absorption: [0.0; 2],
            parry: ((or(model.map(|model| model.parry_rate), 10.0 + steps) + mods.parry_rate_flat)
                * (1.0 + mods.parry_rate_pct / 100.0)).max(1.0),
            block: 0.0,
            balance: 0.85,
            exposed: mods.damage_taken_pct,
        }
    }
}

/// `points` adds the flat damage of the skill, which monsters do not use here.
fn strike(from: &Side, to: &Side, skill: &RefSkillData, points: bool) -> DamageHitInstance {
    let mut rng = rand::rng();
    let miss = DamageHitInstance { amount: 0, is_crit: false, is_blocked: true, is_knockdown: false, is_knockback: false };
    if to.block > 0.0 && rng.random_range(0.0f32..100.0) < to.block.min(75.0) {
        return miss;
    }
    let (kind, coefficient, lowest, highest) = skill.params.iter().find_map(|param| match *param {
        SkillParam::Attack { kind, phys, min, max, .. } => Some((kind, phys, min, max)),
        _ => None,
    }).unwrap_or((5, 100, 0, 0));
    let magical = matches!(kind, 8..=10);
    let index = usize::from(magical);
    let (level, other) = (i32::from(from.level), i32::from(to.level));
    let ratio = calc_attack_parry_ratio(from.hit, to.parry, level, other);
    let [low, high] = from.attack[index];
    let is_crit = !magical && rng.random_range(0.0f32..100.0) < from.critical.clamp(0.0, 90.0);
    let flat = if points { rng.random_range(lowest..=highest.max(lowest)) } else { 0 };
    let input = OrdinaryDamageInput {
        rolled_v: low + (high - low) * ratio,
        flags: if is_crit { HIT_FLAG_CRITICAL } else { HIT_FLAG_NONE } | if flat > 0 { HIT_FLAG_SKILL_FLAT_ADD } else { HIT_FLAG_NONE },
        skill_flat_add: flat,
        target_def: to.defense[index],
        target_abs: to.absorption[index],
        desc_pct: if coefficient == 0 { 100 } else { coefficient },
        attacker_level: level,
        target_level: other,
        attacker_balance: from.balance,
        target_coeff: 1.0 + to.exposed / 100.0,
        ..Default::default()
    };
    let amount = if magical { calc_ordinary_magical_damage(&input) } else { calc_ordinary_physical_damage(&input) };
    DamageHitInstance { amount, is_crit, is_blocked: false, ..miss }
}

/// A monster strikes the pet instead of its master.
pub(in crate::game::companions) fn suffered(
    source: &GameEntity, monster: &Monster, skill: &RefSkillData, pet: &Pet, active: &Active,
) -> DamageHitInstance {
    let stats = growth::stats(pet, &active.fellow.status.aggregate_modifiers());
    strike(&Side::of_monster(source, monster, None), &Side::of_fellow(pet, &stats), skill, false)
}
