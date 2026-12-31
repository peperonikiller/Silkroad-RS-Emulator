use crate::agent::component::MovementState;
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::{AgentState, AgentStateQueue, Dead, Idle, Transition};
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Invisible;
use crate::comp::{GameEntity, Health};
use crate::ext::Navmesh;
use crate::game::contest::Contests;
use crate::game::fortress::guards::Guard;
use crate::game::instance::stone::{Besieger, GuardianStone};
use crate::game::recovery::Recovery;
use bevy::prelude::*;
use cgmath::MetricSpace;
use rand::{rng, RngExt};
use silkroad_game_base::{BadStatusType, GlobalLocation, MovementSpeed, Vector2Ext};
use std::time::Duration;

pub(crate) fn movement_monster(
    lookup: Option<Res<crate::world::EntityLookup>>,
    pets: Query<(Entity, &super::companions::CombatPet, &Position, &Health), Without<Monster>>,
    mut monsters: Query<
        (
            (Entity, &Position, &GameEntity, Option<&super::companions::ambush::Raider>, Option<&Guard>, Option<&Besieger>),
            &mut RandomStroll,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &mut MovementState,
            &mut Monster,
            &mut Health,
            &mut DamageReceiver,
            Has<Idle>,
            Option<&ActiveStatusEffects>,
        ),
        (Without<Dead>, Without<Player>),
    >,
    players: Query<(Entity, &Position, &Health, &Player, Option<&ActiveStatusEffects>, Option<&Contests>), (Without<Monster>, Without<Recovery>, Without<Invisible>, Without<crate::game::stealth::Hidden>)>,
    carts: Query<(&super::companions::raid::Cart, &Position, &Health), Without<Monster>>,
    stones: Query<(&Position, &Health), (With<GuardianStone>, Without<Monster>)>,
    delta: Res<Time>,
    navmesh: Res<Navmesh>,
    settings: Res<crate::config::GameConfig>,
    views: Query<&crate::comp::visibility::Visibility>,
    mut commands: Commands,
    mut scan_elapsed: Local<Duration>,
    mut slots: Local<super::target_limit::Slots>,
) {
    *scan_elapsed += delta.delta();
    let scan = *scan_elapsed >= Duration::from_millis(250);
    if scan {
        *scan_elapsed = Duration::ZERO;
    }
    slots.rebuild(monsters.iter().filter_map(|((mob, ..), _, goal, _, _, _, hp, ..)| {
        Some((mob, goal.attack_target().filter(|_| !hp.is_dead())?))
    }));
    for ((entity, pos, identity, raid, guard, siege), mut stroll, mut goal, mut states, mut speed, mut monster, mut health, mut damage_receiver, idle, status) in &mut monsters {
        if health.is_dead() { continue; }
        // Only unsolicited proximity attacks wait. A fight, a scripted
        // target or a fortress guard never needs to wait for a sight scan.
        if !stroll.sight_delay.is_zero() {
            stroll.sight_delay = if guard.is_some() || goal.attack_target().is_some()
                || monster.target.is_some() || damage_receiver.has_threat()
            {
                Duration::ZERO
            } else {
                stroll.sight_delay.saturating_sub(delta.delta())
            };
        }
        // It is after other monsters, see `hostility::tempted`.
        if status.is_some_and(|status| status.bad_status.has(BadStatusType::Confusion)) {
            continue;
        }
        if let Some(raid) = raid {
            // A caravan can travel arbitrarily far from the spawn. Keep the
            // pathfinder's town exclusion but move the leash with the pursuer.
            let pursuit = || {
                let (_, owner, hp, player, ..) = players.get(raid.owner).ok()?;
                let (cart, transport, cart_hp) = carts.get(raid.cart).ok()?;
                let radius = views.get(raid.owner).ok()?.visibility_radius;
                if cart.owner != raid.owner || cart.in_town || hp.is_dead() || cart_hp.is_dead()
                    || player.character.state != silkroad_game_base::SpawningState::Finished
                    || crate::world::monster_data::is_town(pos.location().region())
                    || crate::world::monster_data::is_town(owner.location().region())
                    || crate::world::monster_data::is_town(transport.location().region())
                    || pos.distance_to(owner) > radius * radius
                    || transport.copy_number() != pos.copy_number()
                {
                    return None;
                }
                let cart_near = pos.distance_to(transport) <= radius * radius;
                let choices = if goal.attack_target().or(monster.target) == Some(raid.cart) {
                    [raid.cart, raid.owner]
                } else {
                    [raid.owner, raid.cart]
                };
                let target = choices.into_iter().find(|&id| {
                    (id != raid.cart || cart_near) && slots.available(entity, id)
                });
                Some((target, radius))
            };
            let Some((target, radius)) = pursuit() else {
                slots.change(entity, goal.attack_target(), None);
                goal.reset();
                commands.entity(entity).try_despawn();
                continue;
            };
            slots.change(entity, goal.attack_target(), target);
            let Some(target) = target else {
                if goal.has_goal() {
                    goal.reset();
                    if !idle { states.push(Transition::force(AgentState::Idle)); }
                }
                monster.target = None;
                continue;
            };
            stroll.center = pos.location();
            stroll.leash = radius;
            if goal.attack_target() != Some(target) {
                // Reacquire after a failed waypoint or a lost attack goal.
                goal.switch_goal(AgentGoal::attacking(target));
                if !idle {
                    states.push(Transition::force(AgentState::Idle));
                }
            }
            monster.target = Some(target);
            if **speed != MovementSpeed::Running {
                **speed = MovementSpeed::Running;
            }
            continue;
        }
        let stands = |stone| stones.get(stone).is_ok_and(|(place, health)| place.copy_number() == pos.copy_number() && !health.is_dead());
        if let Some(stone) = siege.map(|siege| siege.stone).filter(|&stone| stands(stone)) {
            let player = goal.attack_target().filter(|&target| {
                players.get(target).is_ok_and(|(_, place, health, player, ..)| place.copy_number() == pos.copy_number()
                    && player.character.state == silkroad_game_base::SpawningState::Finished && !health.is_dead())
            });
            let target = player.filter(|&id| slots.available(entity, id)).unwrap_or(stone);
            slots.change(entity, goal.attack_target(), Some(target));
            if goal.attack_target() != Some(target) {
                goal.switch_goal(AgentGoal::attacking(target));
                if !idle {
                    states.push(Transition::force(AgentState::Idle));
                }
            }
            stroll.returning = false;
            monster.target = Some(target);
            if **speed != MovementSpeed::Running {
                **speed = MovementSpeed::Running;
            }
            continue;
        }

        let eligible = |target| {
            players.get(target).is_ok_and(|(_, position, hp, p, _, contests)| {
                guard.is_none_or(|guard| guard.fights(contests)) && position.copy_number() == pos.copy_number()
                    && p.character.state == silkroad_game_base::SpawningState::Finished
                    && !hp.is_dead() && stroll.in_pursuit_area(position.location())
            }) || (guard.is_none() && pets.get(target).is_ok_and(|(_, _, at, hp)| {
                !hp.is_dead() && at.copy_number() == pos.copy_number() && stroll.in_pursuit_area(at.location())
            }))
        };
        // Retarget before starting a leash. Death, stealth and range changes need
        // no new hit. Periodic reevaluation also picks up damage-over-time ticks.
        let current = goal.attack_target();
        let previous = current.or(monster.target);
        // A crowded-out attacker keeps its damage and retries even if passive.
        let waiting_for_slot = previous.is_none() && scan && damage_receiver.has_threat()
            && damage_receiver.waiting_since.is_none();
        let mut lost_waiting_target = false;
        if !stroll.returning && stroll.in_pursuit_area(pos.location())
            && (waiting_for_slot || previous.is_some() && (scan || !current.is_some_and(eligible)))
        {
            let mut crowded = false;
            let mut candidate = |actor| {
                if !eligible(actor) { return None; }
                if slots.available(entity, actor) { return Some(actor); }
                crowded = true;
                None
            };
            let next = damage_receiver.preferred(current, |uid| {
                candidate(lookup.as_ref()?.get_entity_for_id(uid)?)
            }).or_else(|| {
                let owner = previous?;
                if eligible(owner) || guard.is_some() { return None; }
                pets.iter().filter(|(_, body, ..)| body.0 == owner)
                    .find_map(|(pet, ..)| candidate(pet))
            });
            if next.is_none() && crowded && previous.is_some() && !current.is_some_and(eligible) {
                // A full replacement target is not a reason to heal and
                // erase the fight. Retry while it stays within the leash.
                slots.change(entity, current, None);
                if goal.has_goal() {
                    goal.reset();
                    if !idle { states.push(Transition::force(AgentState::Idle)); }
                }
                monster.target = None;
                continue;
            }
            if waiting_for_slot && !crowded && next.is_none() && lookup.is_some() {
                // Even a passive monster waiting its turn must reset if
                // everybody has since left, died or disappeared.
                lost_waiting_target = true;
                goal.reset();
            }
            if let Some(next) = next.filter(|&next| Some(next) != current) {
                goal.switch_goal(AgentGoal::attacking(next));
                if !idle { states.push(Transition::force(AgentState::Idle)); }
            }
        }
        let target = goal.attack_target();
        slots.change(entity, current, target);
        let valid = target.is_some_and(eligible);
        if lost_waiting_target || (monster.target.is_some() && target.is_none()) {
            stroll.returning = true;
        }
        if monster.target != target {
            monster.target = target;
        }
        if let Some(target) = target {
            // A road raider pursues the transport body, which has no Player.
            // Fighters still restricts damage to the assigned shipment.
            let valid = valid || carts.get(target).is_ok_and(|(cart, place, hp)| {
                !cart.in_town && !hp.is_dead() && place.copy_number() == pos.copy_number()
                    && stroll.in_pursuit_area(place.location())
            });
            if valid && stroll.in_pursuit_area(pos.location()) {
                if damage_receiver.waiting_since.is_some() {
                    damage_receiver.waiting_since = None;
                }
                if **speed != MovementSpeed::Running {
                    **speed = MovementSpeed::Running;
                }
                continue;
            }
            slots.change(entity, Some(target), None);
            stroll.returning = true;
            monster.target = None;
            goal.reset();
            if !idle {
                states.push(Transition::force(AgentState::Idle));
            }
        }

        // A solo death on the spawn point must not instantly erase a Unique
        // fight. Allow re-engagement while idle and reset HP and credit together.
        let waiting = damage_receiver.waiting_since;
        if stroll.returning || waiting.is_some() {
            let distance = pos.location().0.distance2(stroll.home.0);
            // A reserved alternative can finish up to two rings away.
            // Never count an intervening dungeon wall or another floor.
            let settled = idle && !goal.has_goal() && distance <= 27. * 27.
                && navmesh.clear_segment(pos, stroll.home.with_y(stroll.home_floor.unwrap_or(pos.position().0.y)), |_| true);
            if distance <= 4.0 || settled {
                stroll.returning = false;
                goal.reset();
                if super::unique::has_timer(monster.rarity.kind()) && damage_receiver.total_damage() > 0 {
                    let since = *damage_receiver.waiting_since.get_or_insert(delta.elapsed());
                    if delta.elapsed().saturating_sub(since) < Duration::from_secs(30) {
                        continue;
                    }
                }
                // Restore full HP and clear threat when a leashed monster returns home.
                if health.current_health < health.max_health {
                    let missing = health.max_health - health.current_health;
                    health.regenerate(missing);
                }
                *damage_receiver = DamageReceiver::default();
            } else if !goal.has_goal() {
                if **speed != MovementSpeed::Running {
                    **speed = MovementSpeed::Running;
                }
                if let Some(height) = stroll.home_floor.or_else(|| navmesh.walkable_height(stroll.home)) {
                    goal.switch_goal(AgentGoal::moving_to(stroll.home.with_y(height)));
                }
            }
            continue;
        }

        if scan && stroll.sight > 0.0 && stroll.sight_delay.is_zero() && stroll.in_pursuit_area(pos.location()) {
            let mob = entity;
            let target = players
                .iter()
                .filter(|(id, ..)| slots.available(mob, *id))
                .filter_map(|(entity, player, health, p, status, contests)| {
                    if player.copy_number() != pos.copy_number()
                        || p.character.state != silkroad_game_base::SpawningState::Finished
                        || guard.is_some_and(|guard| !guard.fights(contests))
                    {
                        return None;
                    }
                    if status.is_some_and(|status| crate::game::hostility::ignores(status, &monster, identity)) {
                        return None;
                    }
                    let distance = pos.distance_to(player);
                    (distance <= stroll.sight * stroll.sight
                        && !health.is_dead()
                        && stroll.in_pursuit_area(player.location())
                        && navmesh
                            .clear_segment(pos, player, |point| stroll.in_pursuit_area(point)))
                    .then_some((entity, distance))
                })
                .chain(pets.iter().filter_map(|(entity, _, at, hp)| {
                    if !slots.available(mob, entity) || guard.is_some() || hp.is_dead() || pos.copy_number() != at.copy_number() { return None; }
                    let distance = pos.distance_to(at);
                    (distance <= stroll.sight * stroll.sight && stroll.in_pursuit_area(at.location())
                        && navmesh.clear_segment(pos, at, |point| stroll.in_pursuit_area(point)))
                        .then_some((entity, distance))
                }))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((entity, _)) = target {
                slots.change(mob, None, Some(entity));
                if **speed != MovementSpeed::Running {
                    **speed = MovementSpeed::Running;
                }
                goal.switch_goal(AgentGoal::attacking(entity));
                if !idle {
                    states.push(Transition::force(AgentState::Idle));
                }
                continue;
            }
        }

        if !idle || goal.has_goal() || !stroll.check_timer.tick(delta.delta()).is_finished() {
            continue;
        }
        // Natural short wander (40..140 units from current spot, staying inside nest radius)
        // instead of 800-unit cross-field marches that look robotic and desync around obstacles.
        let wander_radius = stroll.radius.min(140.0).max(40.0);
        let destination = (0..8).find_map(|_| {
            let location = GlobalLocation(pos.location().0.random_in_radius(wander_radius));
            let in_nest = stroll.center.0.distance2(location.0) <= stroll.radius * stroll.radius;
            if !in_nest
                || settings.disabled_regions.contains(&location.region().id())
                || !stroll.in_pursuit_area(location)
                || !navmesh.clear_segment(pos, location, |point| stroll.in_pursuit_area(point))
            {
                return None;
            }
            let height = if location.region().is_dungeon() {
                navmesh.footing(pos.position(), location)
            } else {
                navmesh.walkable_height(location)
            };
            height.map(|height| location.with_y(height))
        });
        if let Some(destination) = destination {
            if **speed != MovementSpeed::Walking {
                **speed = MovementSpeed::Walking;
            }
            goal.switch_goal(AgentGoal::moving_to(destination));
        }
        let seconds = rng().random_range(stroll.movement_timer_range.clone());
        stroll.check_timer = Timer::new(Duration::from_secs(seconds), TimerMode::Once);
    }
}

#[test]
fn raiders_follow_a_moving_shipment_until_draw_range_or_safety() {
    use crate::comp::visibility::Visibility;
    use super::companions::{ambush::Raider, raid::Cart};
    use silkroad_definitions::rarity::EntityRarityType;
    use silkroad_game_base::{GlobalPosition, Heading, SpawningState};
    let at = |x| Position::new(GlobalPosition(cgmath::Vector3::new(x, 0., 10_000.)), Heading(0.));
    for on_cart in [true, false] {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<crate::config::GameConfig>()
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
            .add_systems(Update, movement_monster);
        let mut player = Player::for_test("carrier");
        player.character.state = SpawningState::Finished;
        let owner = app.world_mut().spawn((player, at(10_000.), Health::new(100), Visibility::with_radius(550.))).id();
        let cart = app.world_mut().spawn((Cart { owner, in_town: false }, at(10_000.), Health::new(100))).id();
        let target = if on_cart { cart } else { owner };
        let mut goal = GoalTracker::default();
        goal.switch_goal(AgentGoal::attacking(target));
        let mob = app.world_mut().spawn((
            GameEntity { unique_id: 2, ref_id: 3324 }, at(10_000.), Health::new(100),
            RandomStroll::new(at(10_000.).location(), 300., 1..2),
            goal, AgentStateQueue::default(), MovementState::default_monster(),
            Monster { target: Some(target), rarity: EntityRarityType::Normal.into() },
            DamageReceiver::default(), Raider { owner, cart },
        )).id();
        for x in [10_000., 10_400., 10_800.] {
            app.world_mut().entity_mut(mob).insert(at(x));
            for entity in [owner, cart] {
                app.world_mut().entity_mut(entity).insert(at(x + 550.));
            }
            app.world_mut().get_mut::<GoalTracker>(mob).unwrap().reset();
            app.update();
            assert_eq!(app.world().get::<GoalTracker>(mob).unwrap().attack_target(), Some(target));
            assert!(app.world().get::<RandomStroll>(mob).unwrap().in_pursuit_area(at(x + 550.).location()));
        }
        if on_cart {
            app.world_mut().get_mut::<Cart>(cart).unwrap().in_town = true;
        } else {
            app.world_mut().entity_mut(owner).insert(at(11_351.));
        }
        app.update();
        assert!(app.world().get_entity(mob).is_err());
    }
}

#[test]
fn a_monster_stunned_in_mid_swing_keeps_its_target_and_does_not_walk_home() {
    use crate::agent::{component::AgentGoalReachedEvent, goal::apply_goal, state::*};
    use crate::comp::{status::ActiveStatusEffects, GameEntity};
    use silkroad_data::skilldata::{SkillParam, SkillType, TargetOption};
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    use silkroad_game_base::{BadStatusType, GlobalPosition, Heading};
    for mid_swing in [true, false] {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<crate::config::GameConfig>()
            .init_resource::<crate::sync::SynchronizationCollector>()
            .init_resource::<crate::world::EntityLookup>()
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
            .add_message::<StateTransitionEvent>()
            .add_message::<AgentGoalReachedEvent>()
            .add_message::<crate::input::PlayerInputEvent<silkroad_protocol::combat::PerformAction>>()
            .add_message::<crate::event::EntityDeath>()
            .add_systems(
                Update,
                (movement_monster, apply_goal, run_transitions, super::status::tick_status_and_buffs).chain(),
            );
        let at = || Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)), Heading(0.));
        let player = app
            .world_mut()
            .spawn((GameEntity { unique_id: 1, ref_id: 1 }, at(), Health::new(100), Player::for_test("player")))
            .id();
        let mut skill = super::status::tests::dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(1)]);
        skill.target = TargetOption::ENEMY_PLAYER;
        let skill = Box::leak(Box::new(skill));
        let mut stroll = RandomStroll::new(at().location(), 500., 1..2);
        stroll.leash = 500.;
        stroll.home = GlobalLocation(cgmath::Vector2::new(10_100., 10_000.));
        let mut goal = GoalTracker::default();
        goal.switch_goal(AgentGoal::attacking_with(player, skill));
        let mut status = ActiveStatusEffects::default();
        status.bad_status.apply(BadStatusType::Stun, 2_000, 0, 1, 1);
        let mut monster = app.world_mut().spawn((
            GameEntity { unique_id: 2, ref_id: 2 },
            at(),
            Health::new(100),
            stroll,
            goal,
            AgentStateQueue::default(),
            MovementState::default_monster(),
            Monster { target: Some(player), rarity: EntityRarity::new(false, EntityRarityType::Normal) },
            DamageReceiver::default(),
            status,
        ));
        if mid_swing {
            monster.insert(PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(player), skill)));
        } else {
            monster.insert(Idle);
        }
        let monster = monster.id();
        for _ in 0..4 {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(16));
            app.update();
        }
        let monster = app.world().entity(monster);
        assert!(monster.contains::<Idle>() && !monster.contains::<PerformingSkill>());
        assert!(!monster.get::<RandomStroll>().unwrap().returning, "mid_swing={mid_swing}");
        assert_eq!(monster.get::<GoalTracker>().unwrap().attack_target(), Some(player), "mid_swing={mid_swing}");
    }
}

#[test]
fn raiders_reserve_six_per_shipment_and_six_per_carrier() {
    use crate::comp::visibility::Visibility;
    use super::companions::{ambush::Raider, raid::Cart};
    use silkroad_definitions::rarity::EntityRarityType;
    use silkroad_game_base::{GlobalPosition, Heading, SpawningState};
    let at = Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)), Heading(0.));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<crate::config::GameConfig>()
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_systems(Update, (movement_monster, super::target_limit::admit).chain());
    let mut player = Player::for_test("carrier");
    player.character.state = SpawningState::Finished;
    let owner = app.world_mut().spawn((player, at, Health::new(100), Visibility::with_radius(550.))).id();
    let cart = app.world_mut().spawn((Cart { owner, in_town: false }, at, Health::new(100))).id();
    let mut mobs = Vec::new();
    for unique_id in 10..26 {
        let mut goal = GoalTracker::default();
        goal.switch_goal(AgentGoal::attacking(cart));
        mobs.push(app.world_mut().spawn((
            GameEntity { unique_id, ref_id: 3324 }, at, Health::new(100),
            RandomStroll::new(at.location(), 300., 1..2),
            goal, AgentStateQueue::default(), MovementState::default_monster(),
            Monster { target: None, rarity: EntityRarityType::Normal.into() },
            DamageReceiver::default(), Raider { owner, cart },
        )).id());
    }
    let count = |app: &App, target| mobs.iter().filter(|&&id| {
        app.world().get::<GoalTracker>(id).is_some_and(|goal| goal.attack_target() == Some(target))
    }).count();
    for _ in 0..3 {
        app.update();
        assert_eq!((count(&app, cart), count(&app, owner)), (6, 6));
    }
    let first = mobs.iter().find(|&&id| app.world().get::<GoalTracker>(id).unwrap().attack_target() == Some(cart)).unwrap();
    app.world_mut().despawn(*first);
    app.update();
    assert_eq!((count(&app, cart), count(&app, owner)), (6, 6));
}
