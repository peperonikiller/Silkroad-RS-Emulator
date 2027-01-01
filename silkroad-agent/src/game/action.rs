use crate::agent::state::{AgentState, AgentStateQueue, Transition};
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use silkroad_protocol::combat::{SkillPoint, SkillRelease};
use std::time::Duration;
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::comp::net::Client;
use crate::comp::player::{Buffed, Player};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health, Mana};
use crate::comp::monster::Monster;
use crate::event::{DamageReceiveEvent, SkillDefinition};
use crate::game::free_pvp::{may_attack, may_besiege, Kinds};
use crate::world::monster_data::is_town;
use crate::ext::{ActionIdCounter, DbPool};
use crate::game::inventory::clear_persisted_speed_drug;
use crate::game::{disguise, ground, hostility, stealth, trace};
use crate::game::status::{build_skill_buff, is_buff_or_imbue_skill, is_timed_curse, extract_skill_debuffs, roll_states};
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, Update};
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_game_base::AttackSkill;
use silkroad_protocol::combat::{
    ActionTarget, ActionType, DoActionResponseCode, DoActionType, PerformAction, PerformActionError,
    PerformActionResponse, PerformActionUpdate, SkillCastType,
};
use silkroad_protocol::world::SingleBuffRemoved;
use tracing::warn;

#[path="support.rs"]
pub(super) mod support;
pub(super) use support::party_area;
#[cfg(test)]
#[path="action_tests.rs"]
mod tests;
type Actors<'w,'s>=Query<'w,'s,(
        Option<&'static Client>,
        &'static GameEntity,
        Option<&'static mut GoalTracker>,
        Option<&'static Visibility>,
        Option<&'static mut Player>,
        &'static mut Health,
        Option<&'static mut Mana>,
        &'static mut ActiveStatusEffects,
        Option<&'static mut Buffed>,
        Option<&'static mut AgentStateQueue>,
    )>;

pub(crate) struct PendingBuff {
    actor: Entity,
    source: u32,
    instance: u32,
    due: Duration,
    effect: Support,
}
enum Support { Players(support::Cast), Revive(super::revival::Cast), Curse(Curse), Harvest(EntityReference, &'static RefSkillData) }

/// A skill without damage on its way to an enemy. The state lands with the
/// release, as the damage of an attack does.
struct Curse { skill: &'static RefSkillData, caster: EntityReference, target: EntityReference }

impl Curse {
    /// The rules of the request, asked again at the release.
    fn may_land(&self, actors: &Actors, kinds: &Kinds, positions: &Query<&mut Position>,
                bag: Option<&crate::comp::inventory::PlayerInventory>) -> bool {
        let (caster, target) = (self.caster.0, self.target.0);
        let (Ok(from), Ok(to), Some(bag)) = (positions.get(caster), positions.get(target), bag) else { return false };
        actors.get(target).is_ok_and(|row| row.1.unique_id == self.target.1.unique_id && !row.5.is_dead())
            && kinds.get(target).is_ok_and(|(player, monster, ..)| player || monster)
            && may_attack(caster, target, kinds, positions)
            && super::attack::check_hands(self.skill, bag).is_ok()
            && self.link_refusal(actors).is_none()
            && debuff_reach(self.skill, bag.weapon().map(|item| item.reference),
                actors.get(caster).ok().map(|row| row.7), from, to) == Reach::Ready
    }

    fn link_refusal(&self, actors: &Actors) -> Option<PerformActionError> {
        let (Ok(caster), Ok(target)) = (actors.get(self.caster.0), actors.get(self.target.0)) else { return None };
        super::links::refusal(self.skill, false, (self.caster.0, caster.7), (self.target.0, target.7))
    }

    fn land(&self, instance: u32, actors: &mut Actors, ids: &ActionIdCounter,
            collector: &SynchronizationCollector, damage: &mut MessageWriter<DamageReceiveEvent>) {
        let caster = self.caster.1.unique_id;
        if super::links::of(self.skill).is_some() {
            super::links::start(self.skill, (self.caster.0, caster), (self.target.0, self.target.1.unique_id), ids, collector,
                |entity, change| if let Ok(mut row) = actors.get_mut(entity) { change(&mut row.7) });
            damage.write(debuff_threat(self.caster, self.target, self.skill, instance));
            return;
        }
        let extra = actors.get(self.caster.0).map_or_else(|_| Default::default(), |row| super::training::Extra::of(row.7, self.skill));
        let Ok((_, victim, _, _, player, hp, _, mut status, ..)) = actors.get_mut(self.target.0) else { return };
        afflict(self.skill, self.caster, (self.target.0, victim.unique_id), player.is_some(), hp.max_health, extra, &mut status, ids, collector);
        damage.write(debuff_threat(self.caster, self.target, self.skill, instance));
    }
}

/// What a skill without damage does to one enemy.
#[allow(clippy::too_many_arguments)]
pub(super) fn afflict(skill: &'static RefSkillData, source: EntityReference, (victim, uid): (Entity, u32), player: bool, max_health: u32,
                      extra: super::training::Extra, status: &mut ActiveStatusEffects, ids: &ActionIdCounter, collector: &SynchronizationCollector) {
    let caster = source.1.unique_id;
    if player { status.note_player_source(caster); }
    hostility::Trap::plant(skill, source, extra.trap, status);
    let mut states = extract_skill_debuffs(skill);
    extra.mix(&mut states);
    roll_states(states, skill, caster, status);
    if is_timed_curse(skill) {
        let token = match ids.next() { 0 => ids.next(), id => id };
        let curse = build_skill_buff(skill, token, max_health, 0);
        apply_curse(victim, uid, caster, status, curse, collector);
    }
}

pub(super) fn apply_buff(actor: Entity, source: u32, status: &mut ActiveStatusEffects,
              buff: crate::comp::status::ActiveSkillBuff, collector: &SynchronizationCollector) {
    let packet = buff.added(source);
    for token in status.add_or_replace_buff(buff) {
        collector.send_update(Update::update_all(actor, SingleBuffRemoved { count: 1, token }));
    }
    collector.send_update(Update::update_all(actor, packet));
}

/// Everybody sees the curse on its victim, a player or a monster.
fn apply_curse(victim: Entity, victim_uid: u32, caster: u32, status: &mut ActiveStatusEffects,
               mut curse: crate::comp::status::ActiveSkillBuff, collector: &SynchronizationCollector) {
    curse.origin.caster = caster;
    let packet = curse.added(victim_uid);
    for token in status.add_curse(curse, caster) {
        collector.send_update(Update::update_all(victim, SingleBuffRemoved { count: 1, token }));
    }
    collector.send_update(Update::update_all(victim, packet));
}

fn finish(actor: Entity, collector: &SynchronizationCollector) {
    collector.send_update(Update::self_update(actor, PerformActionResponse::Stop(PerformActionError::Completed)));
}

fn blink_destination(pos: &Position, target: &ActionTarget, range: u16, nav: &Navmesh)
    -> Option<silkroad_game_base::GlobalPosition> {
    let ActionTarget::Area(point) = target else { return None };
    let region = silkroad_definitions::Region::new(point.region);
    let here = pos.location().region();
    // The next region may be meant, see `Ground` in the movement messages.
    let within = |value: &i32| region.is_dungeon() || (-1920..3840).contains(value);
    if !within(&point.x) || !within(&point.z) || (region.is_dungeon() || here.is_dungeon()) && region != here {
        return None;
    }
    let end = silkroad_game_base::LocalLocation(point.region.into(),
        cgmath::Vector2::new(point.x as f32, point.z as f32)).to_global();
    let start = pos.location();
    let delta = end.0 - start.0;
    let length = delta.x.hypot(delta.y);
    if length < 1.0 || length > 3840.0 || range == 0 {
        return None;
    }
    player_dash(pos, start + delta * (f32::from(range) / length).min(1.0), nav)
}

/// Where a straight dash to this point ends, if nothing is in the way.
pub(super) fn dash(pos: &Position, end: silkroad_game_base::GlobalLocation, nav: &Navmesh) -> Option<silkroad_game_base::GlobalPosition> {
    if pos.location().region().is_dungeon() {
        return nav.walk(pos, end, |_| true).map(|height| end.with_y(height));
    }
    if super::arena::forbidden(pos.location(), end) {
        return None;
    }
    // Keep the floor traced along the route. Looking up the endpoint again
    // at the takeoff height puts a long uphill dash underneath Hotan's stairs.
    nav.walk(pos, end, |_| true).map(|height| end.with_y(height))
}

/// The same for a player, who may not end up where the client lets nobody in.
pub(super) fn player_dash(pos: &Position, end: silkroad_game_base::GlobalLocation, nav: &Navmesh) -> Option<silkroad_game_base::GlobalPosition> {
    dash(pos, end, nav).filter(|end| !nav.is_closed_place(*end))
}

/// The charge of the warrior (`tel3`) ends this far from its target.
const CHARGE_GAP: f32 = 20.0;

/// Where the attacker stands after a charge. None without a charge, next to the
/// target or with something in the way: then it is a plain blow.
pub(super) fn charge(skill: &RefSkillData, from: &Position, to: &Position, nav: &Navmesh) -> Option<silkroad_game_base::GlobalPosition> {
    skill.params.iter().find(|param| matches!(param, SkillParam::Extension { tag, .. } if tag == "tel3"))?;
    let start = from.location();
    let delta = to.location().0 - start.0;
    let length = delta.x.hypot(delta.y);
    if length <= CHARGE_GAP + 1.0 || from.copy_number() != to.copy_number() {
        return None;
    }
    player_dash(from, start + delta * ((length - CHARGE_GAP) / length), nav)
}

pub(super) fn skill_point(place: silkroad_game_base::GlobalPosition) -> SkillPoint {
    let local = place.to_local();
    SkillPoint {
        region: local.0.id(), x: local.1.x.round() as i32,
        y: local.1.y.round() as i32, z: local.1.z.round() as i32,
    }
}

#[derive(Debug, PartialEq)]
enum Reach { Ready, Approach, Forbidden }

// Debuffs reach as far as an attack with the same weapon and also stop at town
// borders. Distance alone makes the player walk closer, as an attack does.
fn debuff_reach(skill: &RefSkillData, weapon: Option<&RefItemData>, caster: Option<&ActiveStatusEffects>, from: &Position, to: &Position) -> Reach {
    let range = super::training::curse_reach(caster, skill, weapon) + 20.0;
    if is_town(from.location().region()) || is_town(to.location().region()) {
        Reach::Forbidden
    } else if from.distance_to(to) <= range * range {
        Reach::Ready
    } else {
        Reach::Approach
    }
}

/// Skills on a player and on a corpse. The two transformation families have no
/// range of their own. They reach as far as the weapon that they need.
fn support_reach(skill: &RefSkillData, bag: &crate::comp::inventory::PlayerInventory) -> f32 {
    match skill.range {
        0 if disguise::copies(skill) || disguise::harvests(skill) =>
            AttackSkill::get_range_for_attack(skill, bag.weapon().map(|item| item.reference)),
        range => range.into(),
    }
}

fn in_reach(skill: &RefSkillData, bag: &crate::comp::inventory::PlayerInventory, positions: &Query<&mut Position>, from: Entity, to: Entity) -> bool {
    positions.get(from).ok().zip(positions.get(to).ok())
        .is_some_and(|(from, to)| from.distance_to(to) <= support_reach(skill, bag).powi(2))
}

/// A pure debuff draws aggro like an attack that dealt no damage. The empty
/// secondary event adds threat without a second cast packet or an EXP share.
pub(super) fn debuff_threat(source: EntityReference, target: EntityReference, skill: &'static RefSkillData, instance: u32)
    -> DamageReceiveEvent {
    DamageReceiveEvent {
        primary: target,
        source,
        target,
        attack: SkillDefinition { origin: crate::event::DamageOrigin::Effect, skill, instance, prepared: false },
        hits: Vec::new(),
        threat_pct: 100,
    }
}

// B070 support casts with no wind-up apply in stride. Do not confuse the
// buff lifetime or cooldown with its wind-up. Hiding still cancels attacks.
fn mobile_buff(skill: &RefSkillData) -> bool {
    skill.is_grass_walk_speed_buff()
        || (skill.timings.preparation_time == 0 && skill.timings.cast_time == 0
            && !stealth::SightEffect::is_hiding(skill))
}

#[test]
fn instant_imbues_keep_travel_but_prepared_buffs_stop() {
    use silkroad_data::skilldata::SkillType;
    let mut skill = super::status::tests::dummy_skill(SkillType::Imbue, vec![]);
    skill.timings.preparation_time = 0;
    skill.timings.cast_time = 0;
    skill.timings.cooldown = 5000;
    assert!(mobile_buff(&skill));
    skill.type_ = SkillType::Action;
    assert!(mobile_buff(&skill));
    skill.timings.preparation_time = 100;
    assert!(!mobile_buff(&skill));
    skill.timings.preparation_time = 0;
    skill.timings.cast_time = 100;
    assert!(!mobile_buff(&skill));
}

// Buffs start only after all target and resource checks succeed. A forced
// transition also halts continuous movement, which outranks ordinary Idle.
// Preserve a stationary player's attack goal when applying a weapon imbue.
fn stop_cast_movement(mind: &mut GoalTracker, queue: &mut AgentStateQueue, moving: bool) {
    if moving || (mind.has_goal() && mind.can_stop_movement()) {
        mind.reset();
        queue.clear();
        queue.push(Transition::force(AgentState::Idle));
    }
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_grass_walk_speed_ranks_keep_moving() {
    let skills = crate::world::packed_test_skills();
    let mut counts = (0, 0);
    for rank in skills.iter() {
        let speed = matches!(rank.group, 260 | 262 | 769);
        assert_eq!(rank.is_grass_walk_speed_buff(), speed, "{}", rank.id);
        if matches!(rank.type_, silkroad_data::skilldata::SkillType::Imbue)
            && rank.timings.preparation_time == 0 && rank.timings.cast_time == 0 {
            // Some socket stone effects also use the Imbue type but grant stealth.
            assert_eq!(mobile_buff(rank), !stealth::SightEffect::is_hiding(rank), "{}", rank.id);
        }
        if speed {
            assert!(mobile_buff(rank));
            counts.0 += 1;
        } else if matches!(rank.group, 261 | 768) {
            counts.1 += 1;
        }
    }
    assert_eq!(counts, (32, 20));
}

#[test]
fn debuffs_reach_as_far_as_attacks_and_not_into_town() {
    use silkroad_data::skilldata::SkillType;
    use silkroad_game_base::{GlobalPosition, Heading, LocalPosition};
    let mut skill = super::status::tests::dummy_skill(SkillType::Action, vec![]);
    skill.range = 100;
    let at = |x: f32| Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.));
    assert_eq!(debuff_reach(&skill, None, None, &at(0.), &at(120.)), Reach::Ready);
    assert_eq!(debuff_reach(&skill, None, None, &at(0.), &at(121.)), Reach::Approach);
    assert_eq!(debuff_reach(&skill, None, None, &at(0.), &at(900.)), Reach::Approach);
    // Jangan, from data/town-regions-1696.tsv.
    let town = LocalPosition(silkroad_definitions::Region::new(25000), cgmath::Vector3::new(500., 0., 500.));
    let town = Position::new(town.to_global(), Heading(0.));
    assert!(is_town(town.location().region()));
    assert_eq!(debuff_reach(&skill, None, None, &town, &town), Reach::Forbidden);
    assert_eq!(debuff_reach(&skill, None, None, &at(0.), &town), Reach::Forbidden);
}

#[test]
fn accepted_support_stops_moving_and_queued_travel_only() {
    use crate::agent::{component::AgentGoalReachedEvent, state::*};
    use silkroad_game_base::Heading;
    let mut app = App::new();
    app.add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_systems(Update, run_transitions);
    let mut mind = GoalTracker::default();
    let mut queue = AgentStateQueue::default();
    let target = MovementTarget::Direction(Heading(90.));
    mind.switch_goal_notified(AgentGoal::moving_in_direction(Heading(90.)));
    queue.push(Transition::new(AgentState::Moving(target)));
    stop_cast_movement(&mut mind, &mut queue, true);
    assert!(!mind.has_goal() && !mind.should_notify());
    let actor = app.world_mut().spawn((queue, Moving::new(target))).id();
    app.update();
    assert!(app.world().entity(actor).contains::<Idle>());
    let mut queue = AgentStateQueue::default();
    mind.switch_goal(AgentGoal::follow(actor, 10.));
    stop_cast_movement(&mut mind, &mut queue, false);
    assert!(!mind.has_goal());
    mind.switch_goal(AgentGoal::attacking(actor));
    stop_cast_movement(&mut mind, &mut queue, false);
    assert!(mind.is_attacking());
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_action(
    mut actors: Actors,
    time: Res<Time>,
    navmesh: Res<Navmesh>,
    motion: (Query<&mut Position>, Query<(), With<crate::agent::state::Moving>>, Query<&crate::comp::player::PendingReturnScroll>,
             Query<(), With<super::recovery::Recovery>>, Query<(), With<super::arena::FlagCarrier>>),
    mut revival: super::revival::Revival,
    parties: Res<super::party::Parties>,
    mut pulses:ResMut<super::pulses::Pulses>,
    #[cfg(feature = "riding-horses")]
    gear: (
        Query<&crate::comp::inventory::PlayerInventory>,
        Res<super::mounts::Rides>,
        Query<&crate::comp::drop::Drop>,
    ),
    #[cfg(not(feature = "riding-horses"))]
    weapons: Query<&crate::comp::inventory::PlayerInventory>,
    mut pending: Local<Vec<PendingBuff>>,
    // Both look at the pets of a player: one changes them, the other asks for cargo.
    (knowledge, mut pets, models, mut looks): (Query<&crate::comp::skill::SkillBook>, ParamSet<(super::companions::Summons, stealth::Obstacles)>,
        disguise::Models, MessageWriter<disguise::Finished>),
    targets: (Res<EntityLookup>, Kinds, MessageWriter<DamageReceiveEvent>),
    (sight, mut marks, mut strikes, mut plants, mut traces): (stealth::Sight, MessageWriter<stealth::MarkAround>, MessageWriter<hostility::Strike>, MessageWriter<ground::Plant>, MessageWriter<trace::Put>),
    collector: Res<SynchronizationCollector>,
    action_ids: Res<ActionIdCounter>,
    (tasks, pool, mut writes): (Res<TaskCreator>, Res<DbPool>, ResMut<ProgressionWrites>),
    mut reader: MessageReader<PlayerInputEvent<PerformAction>>,
) {
    #[cfg(feature = "riding-horses")]
    let (weapons, rides, drops) = gear;
    let (mut positions, moving, returns, away, carriers) = motion;
    let (lookup, kinds, mut damage) = targets;
    revival.expire(time.elapsed());
    pending.retain_mut(|cast| {
        let Ok((Some(_), actor, _, _, _, hp, _, status, ..)) = actors.get(cast.actor) else {
            return false;
        };
        if actor.unique_id != cast.source { return false; }
        let interrupted = hp.is_dead() || status.is_action_blocked() || disguise::is_monster(status)
            || matches!(cast.effect, Support::Curse(_)) && (moving.contains(cast.actor) || away.contains(cast.actor));
        if !interrupted && time.elapsed() < cast.due { return true; }
        let targets=match &cast.effect {
            Support::Players(c) if !interrupted && sight.can_see(cast.actor, c.main) && (!super::devil::spirit_skill(c.skill)
                || weapons.get(cast.actor).is_ok_and(|bag| super::devil::grants(bag, c.skill.ref_id))) => c.resolve(cast.actor,&actors,&positions,&parties,&navmesh).ok()
                .filter(|_| !disguise::copies(c.skill) || actors.get(c.main).is_ok_and(|row| models.copy_refusal(c.skill, cast.actor, (c.main, row.7)).is_none())),
            _=>None,
        };
        // An ally may leave the party, accept a different resurrection or
        // return to town during wind-up. Only report success if an offer
        // can still be delivered to at least one original recipient.
        let interrupted = interrupted || match &cast.effect {
            Support::Players(_) => targets.is_none(),
            Support::Revive(c) => !c.recipients.iter().any(|&target|
                revival.valid(cast.actor, target, c, &positions, &navmesh)),
            Support::Harvest(corpse, skill) => !weapons.get(cast.actor).is_ok_and(|bag| models.harvest_refusal(skill, *corpse).is_none()
                && in_reach(skill, bag, &positions, cast.actor, corpse.0)),
            Support::Curse(c) => away.contains(c.target.0) || !sight.can_see(c.caster.0, c.target.0)
                || !c.may_land(&actors, &kinds, &positions, weapons.get(cast.actor).ok()),
        };
        let instance = cast.instance;
        let release = if interrupted {
            SkillRelease::Failure { error: 0, instance }
        } else {
            SkillRelease::Success { instance, target: match &cast.effect {Support::Revive(c)=>c.target,Support::Players(c)=>c.target,Support::Curse(c)=>c.target.1.unique_id,Support::Harvest(corpse, _)=>corpse.1.unique_id}, kind: ActionType::None }
        };
        collector.send_update(Update::update_all(cast.actor, release));
        if !interrupted {
            match &cast.effect {
                Support::Players(c) if stealth::SightEffect::is_mark(c.skill) => {
                    marks.write(stealth::MarkAround { caster: cast.actor, skill: c.skill });
                },
                Support::Players(c) if trace::marks(c.skill) => {
                    traces.write(trace::Put { caster: cast.actor, target: c.main, skill: c.skill });
                },
                Support::Players(c) if disguise::copies(c.skill) => {
                    looks.write(disguise::Finished::Copy { caster: cast.actor, target: c.main, skill: c.skill });
                },
                Support::Harvest(corpse, skill) => {
                    looks.write(disguise::Finished::Harvest { caster: cast.actor, corpse: *corpse, skill });
                },
                Support::Players(c) if ground::lies(c.skill) => {
                    if let Ok(identity) = actors.get(cast.actor).map(|row| *row.1) {
                        plants.write(ground::Plant { planter: EntityReference(cast.actor, identity), skill: c.skill });
                    }
                },
                Support::Players(c) if hostility::strikes_around(c.skill) => {
                    if let Ok(identity) = actors.get(cast.actor).map(|row| *row.1) {
                        strikes.write(hostility::Strike { caster: EntityReference(cast.actor, identity), center: cast.actor, skill: c.skill, instance });
                    }
                },
                Support::Players(c)=>c.release(cast.actor,targets.as_deref().unwrap_or_default(),&mut actors,
                    &action_ids,&collector,&mut pulses),
                Support::Revive(c)=>revival.release(cast.actor,cast.source,c,&positions,&navmesh,time.elapsed()),
                Support::Curse(c)=>{
                    c.land(instance,&mut actors,&action_ids,&collector,&mut damage);
                    if hostility::spreads(c.skill) {
                        strikes.write(hostility::Strike { caster: c.caster, center: c.target.0, skill: c.skill, instance });
                    }
                },
            }
        }
        finish(cast.actor, &collector);
        tracing::info!(instance, interrupted, "B071 buff release and B074 completion");
        false
    });
    for event in reader.read() {
        // A request about a hidden player gets the answer for one that does not exist.
        let find = |uid: u32| lookup.get_entity_for_id(uid).filter(|&other| sight.can_see(event.player, other));
        let fights = matches!(event.input, PerformAction::Do(DoActionType::Attack { .. } | DoActionType::UseSkill { .. }));
        // Refuse before paying costs, queuing a chase or starting a cooldown.
        let protected = |entity| super::free_pvp::untouchable(&kinds, entity);
        let blocked = match &event.input {
            PerformAction::Do(DoActionType::Attack { target: ActionTarget::Entity(uid) }) => {
                find(*uid).is_some_and(protected)
            },
            PerformAction::Do(DoActionType::UseSkill { ref_id, target: ActionTarget::Entity(uid) }) => {
                find(*uid).is_some_and(protected) && WorldData::skills().find_id(*ref_id).is_some_and(|skill| {
                    use silkroad_data::skilldata::TargetOption as T;
                    skill.target.intersects(T::ENEMY_PLAYER) && !skill.target.intersects(T::ALLY | T::PARTY)
                })
            },
            _ => false,
        };
        if fights && (protected(event.player) || blocked) {
            if let Ok((Some(client), ..)) = actors.get(event.player) {
                client.reject_action(PerformActionError::Untouchable);
            }
            continue;
        }
        if fights && carriers.contains(event.player) {
            if let Ok((Some(client), ..)) = actors.get(event.player) {
                client.reject_action(PerformActionError::FlagCarrier);
            }
            continue;
        }
        // Trace, approach, pickup and dash skills can move an actor without a 7021.
        if returns.get(event.player).is_ok_and(|scroll| scroll.town()) && !matches!(event.input, PerformAction::Stop) {
            if let Ok((Some(client), ..)) = actors.get(event.player) {
                client.reject_action(PerformActionError::InvalidTarget);
            }
            continue;
        }
        #[cfg(feature = "riding-horses")]
        if rides.mounted(event.player) && !matches!(event.input, PerformAction::Stop)
            && !matches!(&event.input,
                PerformAction::Do(DoActionType::PickupItem { target: ActionTarget::Entity(uid) })
                    if rides.on_transport(event.player) && find(*uid).and_then(|target| drops.get(target).ok())
                        .is_some_and(|drop| super::companions::is_trade_goods(drop.item.reference)))
        {
            if let Ok((Some(client), ..)) = actors.get(event.player) {
                client.reject_action(PerformActionError::InvalidTarget);
            }
            continue;
        }
        if let Some(i) = pending.iter().position(|c| c.actor == event.player) {
            if matches!(event.input, PerformAction::Stop) {
                let cast = pending.swap_remove(i);
                collector.send_update(Update::update_all(event.player,
                    SkillRelease::Failure { error: 0, instance: cast.instance }));
                finish(event.player, &collector);
            } else if let Ok((Some(client), ..)) = actors.get(event.player) {
                client.reject_action(PerformActionError::Cooldown);
            }
            continue;
        }
        tracing::info!(player = ?event.player, action = ?event.input, "7074 action request");
        // Read-only pre-check for Trace target (avoids borrowing two entities simultaneously)
        if let PerformAction::Do(DoActionType::Trace { target }) = &event.input {
            let target_entity = match target {
                ActionTarget::Entity(uid) => find(*uid),
                _ => None,
            };
            let target_is_alive_player = target_entity.is_some_and(|ent| {
                actors
                    .get(ent)
                    .is_ok_and(|row| row.4.is_some() && !row.5.is_dead())
            });
            let Ok((Some(client), _, Some(mut mind), Some(visibility), _, _, _, _, _, _)) =
                actors.get_mut(event.player)
            else {
                continue;
            };
            let Some(target_ent) = target_entity.filter(|&ent| {
                target_is_alive_player && visibility.entities_in_radius.iter().any(|entry| entry.0 == ent)
            }) else {
                client.reject_action(PerformActionError::InvalidTarget);
                continue;
            };
            mind.switch_goal(AgentGoal::follow(target_ent, 30.0));
            client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
            continue;
        }

        // Handle Buff / Imbue / Heal / Cure / Enemy Debuff skills with possible non-self target
        if let PerformAction::Do(DoActionType::UseSkill { ref_id, target }) = &event.input {
            let Some(skill) = WorldData::skills().find_id(*ref_id) else {
                if let Ok((Some(client), ..)) = actors.get(event.player) {
                    client.reject_action(PerformActionError::NotLearned);
                }
                continue;
            };

            // The client may name the selected monster. These need nobody.
            let target = if hostility::strikes_around(skill) || ground::lies(skill) { &ActionTarget::None } else { target };

            // Socket ranks are borrowed only while the granting gear is worn.
            let learned = knowledge.get(event.player).is_ok_and(|book| book.knows_rank(skill.group, skill.level));
            let socket = weapons.get(event.player).is_ok_and(|bag| super::alchemy::sockets::grants(bag, skill));
            tracing::info!(skill = *ref_id, learned, socket, "skill check");
            let granted = if super::devil::spirit_skill(skill) {
                weapons.get(event.player).is_ok_and(|bag| super::devil::grants(bag, *ref_id))
            } else {
                learned || socket
                    || actors.get(event.player).is_ok_and(|(_, _, _, _, _, _, _, status, ..)| disguise::form_grants(status, skill))
            };
            if matches!(skill.type_, silkroad_data::skilldata::SkillType::Passive)
                || !granted
                || crate::agent::chain::is_follow_up(skill.ref_id)
            {
                if let Ok((Some(client), ..)) = actors.get(event.player) {
                    client.reject_action(PerformActionError::NotLearned);
                }
                continue;
            }

            if let Ok((Some(client), _, _, _, _, _, _, status, ..)) = actors.get(event.player) {
                if let Some(error) = disguise::skill_refusal(status, skill) {
                    client.reject_action(error);
                    continue;
                }
            }
            if let Ok((Some(client),_,_,_,Some(player),..))=actors.get(event.player) {
                if player.timers.blocked(skill.group,time.elapsed()){
                    client.reject_action(PerformActionError::Cooldown);
                    continue;
                }
            }
            if matches!(skill.group, 983 | 984) {
                let Ok((Some(client), actor, _, _, Some(mut player), hp, _, status, ..)) =
                    actors.get_mut(event.player) else { continue };
                let self_cast = match target {
                    ActionTarget::None => true,
                    ActionTarget::Entity(id) => *id == 0 || *id == actor.unique_id,
                    _ => false,
                };
                // Both instruments are instant, free, learned self casts in 1.696.
                let eligible = learned && self_cast && !hp.is_dead() && !status.is_action_blocked()
                    && skill.consumed_hp == 0 && skill.consumed_mp == 0
                    && skill.timings.preparation_time == 0 && skill.timings.cast_time == 0;
                let called = positions.get(event.player).ok().zip(weapons.get(event.player).ok()).filter(|_| eligible)
                    .map_or(Err(PerformActionError::InvalidTarget), |(pos, bag)| {
                        pets.p0().call(event.player, *actor, &player, pos, bag, skill)
                    });
                if let Err(error) = called {
                    client.reject_action(error);
                    continue;
                }
                player.timers.cast(skill.group, skill.timings.cooldown, skill.timings.next_delay, time.elapsed());
                client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                let instance = match action_ids.next() { 0 => action_ids.next(), id => id };
                collector.send_update(Update::update_all(event.player, PerformActionUpdate::Success {
                    cast_type: SkillCastType::Buff, unknown: 0x30, skill_id: skill.ref_id,
                    source: actor.unique_id, instance, unknown_4: 0, target: actor.unique_id,
                    unknown_5: 1, kind: ActionType::None,
                }));
                finish(event.player, &collector);
                continue;
            }
            // Support skills bypass the attack goal. Enforce the same weapon
            // and shield requirements before starting a cooldown or charging MP.
            if let Err(error) = weapons.get(event.player)
                .map_err(|_| PerformActionError::InvalidWeapon)
                .and_then(|bag| super::attack::check_hands(skill, bag))
            {
                if let Ok((Some(client), ..)) = actors.get(event.player) {
                    client.reject_action(error);
                }
                continue;
            }
            if skill.params.iter().any(|p|matches!(p,SkillParam::SummonBird{..}))
                && !weapons.get(event.player).is_ok_and(|inv|super::hawk::bow(inv).is_some()){
                if let Ok((Some(client),..))=actors.get(event.player){client.reject_action(PerformActionError::InvalidTarget);}
                continue;
            }
            let cap=skill.params.iter().find_map(|p| match *p{SkillParam::Resurrect{max_level,..}=>Some(max_level),_=>None});
            if cap.is_some() || is_buff_or_imbue_skill(skill) {
                let mut revive=None;
                let mut friendly=None;
                let mut approach=None;
                if let Some(limit)=cap {
                    let Ok((Some(client),actor,..))=actors.get(event.player) else {continue};
                    let uid=match target {ActionTarget::Entity(uid) if *uid!=0=>*uid,_=>actor.unique_id};
                    let Some(mut cast)=super::revival::Cast::new(skill,uid,limit) else {
                        client.reject_action(PerformActionError::InvalidTarget);continue;
                    };
                    if cast.group {cast.target=actor.unique_id;}
                    cast.recipients=revival.candidates(event.player,find(uid),cast.group)
                        .into_iter().filter(|&e|revival.valid(event.player,e,&cast,&positions,&navmesh)).collect();
                    if cast.recipients.is_empty(){client.reject_action(PerformActionError::InvalidTarget);continue;}
                    revive=Some(cast);
                }
                let blink = skill.params.iter().find_map(|p| match p {
                    SkillParam::Teleport { distance, .. } => Some(*distance),
                    SkillParam::Extension{tag,values} if tag=="tel2" => values.get(1).and_then(|v|u16::try_from(*v).ok()),
                    _ => None,
                });
                let mut harvest = None;
                if disguise::harvests(skill) {
                    let Ok((Some(client), ..)) = actors.get(event.player) else { continue };
                    let ActionTarget::Entity(uid) = target else { client.reject_action(PerformActionError::InvalidTarget); continue };
                    let corpse = find(*uid).and_then(|entity| Some(EntityReference(entity, *actors.get(entity).ok()?.1)));
                    let refusal = match (corpse, weapons.get(event.player)) {
                        (Some(corpse), Ok(bag)) => models.harvest_refusal(skill, corpse).or_else(|| disguise::no_room(bag))
                            .or((!in_reach(skill, bag, &positions, event.player, corpse.0)).then_some(PerformActionError::InvalidDistance)),
                        _ => Some(PerformActionError::InvalidTarget),
                    };
                    if let Some(error) = refusal {
                        client.reject_action(error);
                        continue;
                    }
                    harvest = corpse;
                }
                if blink.is_none() && revive.is_none() && harvest.is_none() {
                    use silkroad_data::skilldata::TargetOption as T;
                    let Ok((Some(client),actor,..))=actors.get(event.player) else{continue};
                    let uid=match target{ ActionTarget::Entity(id) if *id!=0=>*id,_=>actor.unique_id };
                    if super::devil::spirit_skill(skill) && uid != actor.unique_id {
                        client.reject_action(PerformActionError::InvalidTarget);
                        continue;
                    }
                    let main=if uid==actor.unique_id {Some(event.player)} else {find(uid)};
                    let Some(main)=main else {client.reject_action(PerformActionError::InvalidTarget);continue};
                    // A debuff for enemies only. Anything an ally may receive stays support.
                    let opponent=main!=event.player && skill.target.intersects(T::ENEMY_PLAYER)
                        && !skill.target.intersects(T::ALLY|T::PARTY)
                        && kinds.get(main).is_ok_and(|(player,..)|player)
                        && may_attack(event.player,main,&kinds,&positions);
                    if !opponent && actors.get(main).is_ok_and(|row|row.4.is_some()){
                        if disguise::copies(skill) {
                            if let Some(error) = actors.get(main).ok().and_then(|row| models.copy_refusal(skill, event.player, (main, row.7))) {
                                client.reject_action(error);
                                continue;
                            }
                        }
                        let reach = weapons.get(event.player).map_or(0.0, |bag| support_reach(skill, bag));
                        let cast=support::Cast{skill,target:uid,main,reach};
                        match cast.resolve(event.player,&actors,&positions,&parties,&navmesh){
                            Ok(recipients)=>friendly=Some((cast,recipients)),
                            Err(PerformActionError::InvalidDistance)
                                if cast.can_approach(event.player, &positions, &parties, &navmesh) =>
                            {
                                approach = Some(AgentGoal::party_buff(main, skill));
                            }
                            Err(err)=>{client.reject_action(err);continue}
                        }
                    } else if !opponent && !skill.target.intersects(T::ENEMY_MONSTER){
                        client.reject_action(PerformActionError::InvalidTarget);continue
                    } else {
                        if !(opponent || kinds.get(main).is_ok_and(|(_, monster, ..)| monster))
                            || !actors.get(main).is_ok_and(|row| !row.5.is_dead()) {
                            client.reject_action(PerformActionError::InvalidTarget);
                            continue;
                        }
                        let bearer = |entity| actors.get(entity).ok().map(|row| (entity, row.7));
                        if let Some(error) = bearer(event.player).zip(bearer(main))
                            .and_then(|(caster, target)| super::links::refusal(skill, false, caster, target)) {
                            client.reject_action(error);
                            continue;
                        }
                        let weapon = weapons.get(event.player).ok().and_then(|bag| bag.weapon()).map(|item| item.reference);
                        let (Ok(from), Ok(to)) = (positions.get(event.player), positions.get(main)) else {
                            client.reject_action(PerformActionError::InvalidTarget);
                            continue;
                        };
                        let own = actors.get(event.player).ok().map(|row| row.7);
                        if own.is_some_and(|own| own.bad_status.fears(uid)) {
                            client.reject_action(PerformActionError::InvalidTarget);
                            continue;
                        }
                        match debuff_reach(skill, weapon, own, from, to) {
                            Reach::Ready => {},
                            Reach::Approach => approach = Some(AgentGoal::casting(main, skill)),
                            Reach::Forbidden => {
                                client.reject_action(PerformActionError::InvalidDistance);
                                continue;
                            },
                        }
                    }
                }
                let mut result = ActionType::None;
                let hiding = stealth::SightEffect::is_hiding(skill);
                let (caster, resolved_target_uid) = {
                    let Ok((Some(client), game_entity, mind, _, Some(_), mut health, mut mana, mut status, _, queue)) =
                        actors.get_mut(event.player)
                    else {
                        continue;
                    };
                    let blocked = status.is_action_blocked() && !super::cures::usable_while_blocked(skill);
                    if health.is_dead() || blocked {
                        client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                        continue;
                    }
                    if let ActionTarget::Entity(uid) = target {
                        if *uid != 0 && *uid != game_entity.unique_id && find(*uid).is_none() {
                            client.reject_action(PerformActionError::InvalidTarget);
                            continue;
                        }
                    }
                    if hiding && pets.p1().forbid(event.player, &status) {
                        client.reject_action(PerformActionError::InvalidTarget);
                        continue;
                    }
                    if health.current_health <= skill.consumed_hp {
                        client.reject_action(PerformActionError::InsufficientHP);
                        continue;
                    }
                    let destination = if let Some(range) = blink {
                        let Some(dest) = positions.get(event.player).ok()
                            .filter(|_| !status.is_movement_blocked())
                            .and_then(|pos| {
                                let dest = blink_destination(pos, target, range, &navmesh)?;
                                pets.p0().in_transport_range(event.player, pos, dest.to_location()).then_some(dest)
                            }) else {
                            client.reject_action(PerformActionError::InvalidDistance);
                            continue;
                        };
                        Some(dest)
                    } else { None };
                    let price = super::toggles::mp_cost(&status, skill, skill.consumed_mp);
                    if price > 0
                        && !mana.as_ref().is_some_and(|mana| mana.current_mana >= price)
                    {
                        client.reject_action(PerformActionError::InsufficientMP);
                        continue;
                    }
                    // Only the distance is missing. Pay nothing until the
                    // request comes back from there and passes every check.
                    if let Some(goal) = approach {
                        if let Some(mut mind) = mind {
                            mind.switch_goal(goal);
                        }
                        continue;
                    }
                    if !hiding {
                        stealth::end(event.player, &mut status, false, &collector);
                    }
                    if let Some(mana) = mana.as_mut().filter(|_| price > 0) {
                        mana.spend(price);
                    }
                    super::toggles::used_another_skill(event.player, &mut status, &collector);
                    disguise::used_a_skill(event.player, &mut status, &collector);
                    if skill.consumed_hp > 0 {
                        health.reduce(skill.consumed_hp);
                    }
                    if let Some(dest) = destination {
                        if let Some(mut mind) = mind { mind.reset(); }
                        if let Some(mut queue) = queue {
                            queue.clear();
                            queue.push(Transition::force(AgentState::Idle));
                        }
                        let mut position = positions.get_mut(event.player).unwrap();
                        // Phantom and Shadow animate from the previous position
                        // to the validated B070 point. Other teleports still snap.
                        if skill.id.starts_with("SKILL_CH_LIGHTNING_GYEONGGONG_") {
                            position.dash_to(dest);
                        } else {
                            position.move_to(dest);
                        }
                        result = ActionType::Teleport { destination: skill_point(dest) };
                    } else if friendly.is_none() || !mobile_buff(skill) {
                        if let (Some(mut mind), Some(mut queue)) = (mind, queue) {
                            // Otherwise the next swing of a running attack would end hiding at once.
                            stop_cast_movement(&mut mind, &mut queue, hiding || moving.contains(event.player));
                        }
                    }
                    let target_uid = match target {
                        ActionTarget::Entity(uid) if *uid != 0 => *uid,
                        _ => game_entity.unique_id,
                    };
                    (*game_entity, target_uid)
                };
                let caster_uid = caster.unique_id;

                let instance = match action_ids.next() {
                    0 => action_ids.next(),
                    id => id,
                };

                let curse = if friendly.is_none() && revive.is_none() && blink.is_none() && harvest.is_none() {
                    find(resolved_target_uid)
                        .and_then(|e| actors.get(e).ok().map(|row| EntityReference(e, *row.1)))
                        .map(|target| Curse { skill, caster: EntityReference(event.player, caster), target })
                } else { None };
                if let Ok((Some(client), _, _, _, Some(mut player), ..)) = actors.get_mut(event.player) {
                    player.timers.cast(skill.group,skill.timings.cooldown,skill.timings.next_delay,time.elapsed());
                    let delay = skill.timings.preparation_time.saturating_add(skill.timings.cast_time);
                    tracing::info!(instance, skill = skill.ref_id, delay, ?result, "B070 support cast");
                    client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                    collector.send_update(Update::update_all(
                        event.player,
                        PerformActionUpdate::Success {
                            cast_type: SkillCastType::Buff,
                            unknown: 0x30,
                            skill_id: skill.ref_id,
                            source: caster_uid,
                            instance,
                            unknown_4: 0,
                            target: revive.as_ref().map_or(resolved_target_uid,|c|c.target),
                            unknown_5: 1,
                            kind: result,
                        },
                    ));
                    if let Some(cast)=revive {
                        pending.push(PendingBuff{actor:event.player,source:caster_uid,instance,
                            effect:Support::Revive(cast),due:time.elapsed()+Duration::from_millis(delay.into())});
                        continue;
                    }
                    if let Some(corpse) = harvest {
                        pending.push(PendingBuff { actor: event.player, source: caster_uid, instance,
                            effect: Support::Harvest(corpse, skill), due: time.elapsed() + Duration::from_millis(delay.into()) });
                        continue;
                    }
                    if let Some((cast,recipients))=friendly {
                        if delay>0 {
                            pending.push(PendingBuff{actor:event.player,source:caster_uid,instance,
                                effect:Support::Players(cast),due:time.elapsed()+Duration::from_millis(delay.into())});
                            continue;
                        }
                        if stealth::SightEffect::is_mark(skill) {
                            marks.write(stealth::MarkAround { caster: event.player, skill });
                        } else if trace::marks(skill) {
                            traces.write(trace::Put { caster: event.player, target: cast.main, skill });
                        } else if disguise::copies(skill) {
                            looks.write(disguise::Finished::Copy { caster: event.player, target: cast.main, skill });
                        } else if ground::lies(skill) {
                            plants.write(ground::Plant { planter: EntityReference(event.player, caster), skill });
                        } else if hostility::strikes_around(skill) {
                            strikes.write(hostility::Strike { caster: EntityReference(event.player, caster), center: event.player, skill, instance });
                        } else {
                            cast.release(event.player,&recipients,&mut actors,&action_ids,&collector,&mut pulses);
                        }
                    }
                    // The client keeps the pose of a wind-up until B071 (00A29A80).
                    if let Some(curse)=curse {
                        if delay>0 {
                            pending.push(PendingBuff{actor:event.player,source:caster_uid,instance,
                                effect:Support::Curse(curse),due:time.elapsed()+Duration::from_millis(delay.into())});
                            continue;
                        }
                        curse.land(instance,&mut actors,&action_ids,&collector,&mut damage);
                        if hostility::spreads(skill) {
                            strikes.write(hostility::Strike { caster: curse.caster, center: curse.target.0, skill, instance });
                        }
                    }
                    finish(event.player, &collector);
                }
                continue;
            }
        }

        let Ok((Some(client), _, Some(mut mind), _, player, mut health, mut mana, mut status, mut buffs, _)) =
            actors.get_mut(event.player)
        else {
            continue;
        };
        match &event.input {
            PerformAction::Do(action) => match action {
                DoActionType::Attack { target } => match target {
                    ActionTarget::Entity(unique_id) => {
                        if health.is_dead() || status.is_action_blocked() {
                            client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                            continue;
                        }
                        let Some(target) = find(*unique_id) else {
                            client.reject_action(PerformActionError::InvalidTarget);
                            continue;
                        };
                        let allowed = may_besiege(event.player, target, None, &kinds).unwrap_or_else(|| {
                            may_attack(event.player, target, &kinds, &positions)
                                .then_some(())
                                .ok_or(PerformActionError::InvalidTarget)
                        });
                        if let Err(error) = allowed {
                            client.reject_action(error);
                            continue;
                        }

                        mind.switch_goal_notified(AgentGoal::attacking(target));
                    },
                    _ => client.reject_action(PerformActionError::InvalidTarget),
                },
                DoActionType::PickupItem { target } => match target {
                    ActionTarget::Entity(unique_id) => {
                        let Some(target) = find(*unique_id) else {
                            client.reject_action(PerformActionError::InvalidTarget);
                            continue;
                        };

                        mind.switch_goal_notified(AgentGoal::picking_up(target));
                    },
                    _ => client.reject_action(PerformActionError::InvalidTarget),
                },
                DoActionType::Trace { .. } => {},
                DoActionType::UseSkill { ref_id, target } => {
                    if health.is_dead() || status.is_action_blocked() {
                        client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                        continue;
                    }
                    match target {
                        ActionTarget::Entity(unique_id) => {
                            let Some(target) = find(*unique_id) else {
                                client.reject_action(PerformActionError::InvalidTarget);
                                continue;
                            };
                            let skill = WorldData::skills().find_id(*ref_id);
                            let allowed = may_besiege(event.player, target, skill, &kinds).unwrap_or_else(|| {
                                may_attack(event.player, target, &kinds, &positions)
                                    .then_some(())
                                    .ok_or(PerformActionError::InvalidTarget)
                            });
                            if let Err(error) = allowed {
                                client.reject_action(error);
                                continue;
                            }

                            let Some(skill) = skill else {
                                client.reject_action(PerformActionError::NotLearned);
                                continue;
                            };

                            mind.switch_goal_notified(AgentGoal::attacking_with(target, skill));
                        },
                        _ => {
                            warn!("Tried to use an attack skill on unsupported target.");
                            client.reject_action(PerformActionError::InvalidTarget);
                        },
                    }
                },
                DoActionType::CancelBuff { ref_id, .. } | DoActionType::CancelLink { ref_id, .. } => {
                    let named = match action {
                        DoActionType::CancelLink { token, .. } => Some(*token),
                        DoActionType::CancelBuff { target, .. } => target.link_token(),
                        _ => None,
                    }.filter(|&token| status.buffs.iter()
                        .any(|buff| buff.token == token && buff.skill_id == *ref_id && buff.origin.link.is_some()));
                    if let Some(removed) = status.cancel_buff(named.unwrap_or(*ref_id)) {
                        // Otherwise a click would spare the price that running out has.
                        removed.pay_end(&mut health, mana.as_deref_mut());
                        collector.send_update(Update::update_all(
                            event.player,
                            SingleBuffRemoved {
                                count: 1,
                                token: removed.token,
                            },
                        ));
                        client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                        client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                    } else if let Some(buffed) = buffs.as_deref_mut() {
                        let matches_speed = buffed
                            .speed_drug
                            .as_ref()
                            .is_some_and(|sd| sd.skill_id == *ref_id || sd.token == *ref_id);
                        if matches_speed {
                            if let Some(sd) = buffed.speed_drug.take() {
                                collector.send_update(Update::update_all(
                                    event.player,
                                    SingleBuffRemoved {
                                        count: 1,
                                        token: sd.token,
                                    },
                                ));
                                if let Some(p) = player {
                                    clear_persisted_speed_drug(&mut writes, &tasks, &pool, &p);
                                }
                            }
                            client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                            client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                        } else {
                            client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                        }
                    } else {
                        client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                    }
                },
            },
            PerformAction::Stop => {
                mind.reset();
                finish(event.player, &collector);
            },
        }
    }
}
