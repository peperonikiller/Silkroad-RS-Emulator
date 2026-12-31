use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::lost::Refusals;
use crate::agent::state::{
    Dead, Idle, MovementTarget as AgentMovementTarget, Moving, PerformingSkill, PickingUp, SkillParameter,
    SkillProgressState, StateTransitionEvent, AgentState,
};
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::player::{Player, StatPoints};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{drop, EntityReference, GameEntity, Health, Mana};
use rand::RngExt;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use crate::sync::{SynchronizationCollector, Update};
use silkroad_protocol::combat::{ActionType, PerformActionUpdate, SkillRelease};
use crate::event::{ DamageHitInstance, DamageReceiveEvent, SkillDefinition};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::combat_stats::compute_player_combat_stats;
use crate::game::party::Parties;
use crate::game::jobs::{sack, Career};
use crate::comp::skill::SkillBook;
use crate::game::quest::QuestPickup;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::world::WorldData;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use cgmath::{Array, Deg, InnerSpace, Quaternion, Rotation3, Vector2, Vector3, Zero};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use crate::game::attack::{check_hands, monster_support, Cost};
use silkroad_game_base::{
    calc_attack_parry_ratio, calc_mag_int_balance, calc_ordinary_magical_damage, calc_ordinary_physical_damage,
    calc_phy_str_balance, cursed_defense, EquipmentSlot, GlobalLocation, Heading, Item, ItemTypeData, LocalLocation,
    OrdinaryDamageInput, SpawningState, Vector3Ext, HIT_FLAG_BERSERK, HIT_FLAG_CRITICAL, HIT_FLAG_NONE,
    HIT_FLAG_SKILL_FLAT_ADD,
};
use silkroad_protocol::combat::{DoActionResponseCode, PerformActionError, PerformActionResponse};
use silkroad_protocol::inventory::{
    InventoryOperationError, InventoryOperationResult,
};
use silkroad_navmesh::stride::Stride;
use silkroad_protocol::movement::{MovementTarget, PlayerMovementRequest, Rotation};
use std::ops::Deref;
use std::time::Duration;
use tracing::debug;

const EPSYLON: f32 = 1.0;

pub(crate) fn movement_mode(
    mut query: Query<&mut MovementState, With<Client>>,
    mut reader: MessageReader<PlayerInputEvent<silkroad_protocol::movement::SetMovementMode>>,
    mut native: MessageReader<PlayerInputEvent<silkroad_protocol::movement::StanceRequest>>,
    mut posture: Query<(
        &GoalTracker, &mut crate::agent::state::AgentStateQueue, Has<Idle>,
        Has<crate::agent::state::Sitting>, Option<&ActiveStatusEffects>,
    ), (With<Client>, Without<Dead>)>,
) {
    use silkroad_game_base::MovementSpeed;
    use silkroad_protocol::movement::MovementType;
    let local = reader.read().map(|event| (event.player, event.input.mode));
    let official = native.read().filter_map(|event| {
        tracing::debug!(player = ?event.player, action = event.input.action, "704F stance requested");
        if event.input.action == 4 {
            let (goal, mut queue, idle, sitting, status) = posture.get_mut(event.player).ok()?;
            if !goal.has_goal() && !status.is_some_and(ActiveStatusEffects::is_action_blocked) {
                use crate::agent::state::Transition;
                if sitting {
                    queue.push(Transition::force(AgentState::Idle));
                } else if idle {
                    queue.push(Transition::new(AgentState::Sitting));
                }
            }
        }
        event.input.pace().map(|mode| (event.player, mode))
    });
    for (player, mode) in local.chain(official) {
        let Ok(mut state) = query.get_mut(player) else { continue };
        if **state == MovementSpeed::Berserk {
            continue;
        }
        let next = match mode {
            MovementType::Walking => MovementSpeed::Walking,
            MovementType::Running => MovementSpeed::Running,
        };
        if **state != next {
            **state = next;
        }
    }
}

pub(crate) fn movement_input(
    settings: Res<crate::config::GameConfig>,
    mut query: Query<(&Client, &mut Position, &mut GoalTracker, Option<&ActiveStatusEffects>, Option<&crate::comp::player::PendingReturnScroll>),
        Without<crate::agent::state::Pushback>>,
    mut moving: Query<(&mut crate::agent::state::AgentStateQueue, &mut Moving)>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
    navmesh: Res<Navmesh>,
    mut reader: MessageReader<PlayerInputEvent<PlayerMovementRequest>>,
) {
    for event in reader.read() {
        let Ok((client, mut position, mut goal, status, returning)) = query.get_mut(event.player) else {
            continue;
        };
        if returning.is_some_and(crate::comp::player::PendingReturnScroll::town)
            || status.is_some_and(ActiveStatusEffects::is_movement_blocked) {
            continue;
        }
        match event.input.kind {
            MovementTarget::TargetLocation { region, x, y, z } => {
                let local_position = position.position().to_local();
                let mut target_loc = LocalLocation(region.into(), Vector2::new(x as f32, z as f32));
                if !target_loc.0.is_dungeon() {
                    // The client may count from the region next to the one it means.
                    target_loc = target_loc.to_global().to_local();
                }
                if settings.disabled_regions.contains(&target_loc.0.id()) {
                    debug!(identifier = ?client.id(), region, x, z, "Movement refused: the region is switched off");
                    continue;
                }
                // Around the map of a copy there is nothing.
                if position.copy_number() != 0 && !crate::game::instance::one_map(local_position.0, target_loc.0) {
                    debug!(identifier = ?client.id(), region, x, z, "Movement refused: not in this copy");
                    continue;
                }
                // Only a gate leads into a dungeon or out of it.
                let dungeon = target_loc.0.is_dungeon();
                if (dungeon || local_position.0.is_dungeon()) && local_position.0 != target_loc.0 {
                    debug!(identifier = ?client.id(), region, x, z, "Movement refused: only a gate leads there");
                    continue;
                }
                if navmesh.leaves_navmesh(position.location(), target_loc.to_global()) {
                    debug!(identifier = ?client.id(), region, x, y, z, "Movement refused: no map there, from {}", local_position);
                    continue;
                }
                let client_y = y as f32;
                // Preserve client vertical coordinates on bridges, stairs, city walls, and elevated meshes
                // where the terrain-only heightmap reports the ground below the object.
                let target_height = match navmesh.height_for(target_loc) {
                    _ if dungeon => navmesh.dungeon_floor(target_loc.to_global().with_y(client_y)).unwrap_or(client_y),
                    Some(terrain_y) if (terrain_y - 40.0..=terrain_y + 1500.0).contains(&client_y) => client_y,
                    Some(terrain_y) => terrain_y,
                    None => client_y,
                };
                let target_pos = target_loc.with_y(target_height);
                debug!(
                    identifier = ?client.id(),
                    region,
                    x,
                    y,
                    z,
                    target_height,
                    "Movement: {} -> {}",
                    local_position,
                    target_pos
                );
                let destination = target_pos.to_global();
                // A click at our feet clears the goal in apply_goal, but an ordinary
                // Idle transition cannot replace a run that is already in progress.
                if (position.location().0 - destination.to_location().0).magnitude2() < 1.0 {
                    if let Ok((mut queue, _)) = moving.get_mut(event.player) {
                        queue.push(crate::agent::state::Transition::force(AgentState::Idle));
                        position.interrupt_route();
                    }
                }
                goal.switch_goal_notified(AgentGoal::moving_to(destination));
            },
            MovementTarget::Direction { unknown, angle } => {
                let direction = Heading::from(angle);
                debug!(identifier = ?client.id(), "Movement: {} / {}({})", unknown, direction.0, angle);
                if unknown == 0 {
                    // A late key release must not cancel a cast or pickup.
                    if !goal.can_stop_movement() {
                        continue;
                    }
                    if let Ok((mut queue, mut motion)) = moving.get_mut(event.player) {
                        // Mount and dismount also generate a halt. Those must stop at once.
                        #[cfg(feature = "riding-horses")]
                        let on_foot = !rides.as_deref().is_some_and(|rides| rides.mounted(event.player));
                        #[cfg(not(feature = "riding-horses"))]
                        let on_foot = true;
                        if let Some(end) = motion.direction_waypoint.filter(|_| on_foot) {
                            // The official client keeps walking to the last projected point.
                            // Finish it at normal speed, without restarting or extending the leg.
                            motion.bypass_change_detection().parameter = AgentMovementTarget::Location(end);
                            goal.switch_goal(AgentGoal::moving_to(end));
                            continue;
                        }
                        queue.push(crate::agent::state::Transition::force(AgentState::Idle));
                    }
                    goal.reset();
                    position.rotate(direction);
                } else {
                    goal.switch_goal_notified(AgentGoal::moving_in_direction(direction));
                }
            },
        }
    }
}

pub(crate) fn pickup(
    season: Option<Res<crate::game::events::seasonal::Seasonal>>,
    claims: Query<&crate::game::events::claims::Claims>,
    settings: Res<crate::config::GameConfig>,
    mut query: Query<(Entity, &Client, &mut PickingUp, Option<&mut GoalTracker>)>,
    mut players: Query<(&Player, &Client, &Position, &Health, &mut PlayerInventory, &mut GoldPouch, &GameEntity)>,
    time: Res<Time>,
    mut target_query: Query<(&mut drop::Drop, &Position, Has<crate::game::drop::MonsterGold>, Has<crate::game::drop::Released>)>,
    mut parties: ResMut<Parties>,
    mut quest_pickups: MessageWriter<QuestPickup>,
    learned: Query<(&Career, &SkillBook)>,
    mut sacks: Option<ResMut<sack::Pending>>,
    mut writes: ResMut<crate::persistence::ProgressionWrites>,
    mut vitals: ResMut<crate::persistence::VitalWrites>,
    tasks: Res<crate::tasks::TaskCreator>,
    pool: Res<crate::ext::DbPool>,
    mut cmd: Commands,
) {
    let delta = time.delta();
    for (entity, client, mut pickup, goal) in query.iter_mut() {
        if let Some(cooldown) = pickup.cooldown.as_mut() {
            if cooldown.tick(delta).just_finished() {
                // A newer command must not receive the old stop a second time.
                if !(pickup.answered && goal.is_some_and(|goal| goal.has_goal())) {
                    client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                }
                cmd.entity(entity).remove::<PickingUp>().try_insert(Idle);
            }
        } else {
            let (mut drop, position, monster_gold, released) = match target_query.get_mut(pickup.parameter.target) {
                Ok(drop) => drop,
                Err(e) => {
                    // Clients choose the target, so anything other than a drop is a
                    // bad request. Clear the goal or it would retry every tick.
                    debug!("Pickup target is not a drop: {:?}", e);
                    client.reject_action(PerformActionError::InvalidTarget);
                    if let Some(mut goal) = goal {
                        goal.reset();
                    }
                    cmd.entity(entity).remove::<PickingUp>();
                    continue;
                },
            };

            pickup.cooldown = Some(Timer::new(settings.pickup_hold(), TimerMode::Once));
            let Ok((player, _, stands, health, mut inventory, mut gold, identity)) = players.get_mut(entity) else { continue };
            // Only a bag that is busy for a moment is worth another try.
            if inventory.busy() {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                continue;
            }
            // Everything else ends this request, whether it succeeds or not.
            if let Some(mut goal) = goal {
                goal.finish_pickup(pickup.parameter.target);
            }
            if drop.claimed || stands.copy_number() != position.copy_number() {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                continue;
            }
            if drop.quest_id.is_some() {
                // The quest system handles the result later, including a full bag.
                quest_pickups.write(QuestPickup { player: entity, drop: pickup.parameter.target, pet: None });
                continue;
            }
            if !may_pick_up(&drop, entity, identity, player.character.id, &parties) {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::LockedByOthers));
                continue;
            }

            if drop.item.reference.common.ref_id == sack::SPECIAL_BOX {
                let shared = drop.shared_party.filter(|&party| parties.active_loot_party(party));
                if health.is_dead() || player.character.state != SpawningState::Finished
                    || shared.is_some_and(|party| parties.loot_party(entity) != Some(party))
                {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotBePicked));
                    continue;
                }
                let Some(pending) = sacks.as_deref_mut() else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::RequiresSpecialtyBag));
                    continue;
                };
                if pending.dropping(entity) {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                }
                let change = match sack::Pickup::new(
                    entity, pickup.parameter.target, player, learned.get(entity).ok(), drop.item.stack_size(),
                ) {
                    Ok(change) => change,
                    Err(error) => {
                        client.send(InventoryOperationResult::Failure(error));
                        continue;
                    },
                };
                let work = change.save((**pool).clone());
                let Some(result) = writes.enqueue_wallet(&mut vitals, &tasks, player.user.id, player.character.id, work) else {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
                    continue;
                };
                inventory.quest_pending = true;
                drop.claimed = true;
                pending.push(change, result);
                continue;
            }
            if crate::game::companions::is_trade_goods(drop.item.reference) {
                // Only a transport carries goods. It answers in the next frame.
                cmd.entity(entity).try_insert(crate::game::companions::raid::GoodsWanted(pickup.parameter.target));
                continue;
            }
            if !allows_bag_pickup(&drop.item, season.as_deref(), claims.get(entity).ok()) {
                client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotBePicked));
                continue;
            }
            if let ItemTypeData::Gold { amount } = drop.item.type_data {
                let mut mates = parties.gold_mates(entity, &drop);
                let (origin, locked) = (*stands, vitals.held(player.character.id));
                mates.retain(|&mate| !locked && players.get(mate).is_ok_and(|(player, _, position, health, bag, ..)| {
                    player.character.state == SpawningState::Finished
                        && !health.is_dead()
                        && !bag.busy()
                        && !vitals.held(player.character.id)
                        && crate::game::party::in_range(&origin, position)
                }));
                let part = crate::game::party::gold_part(amount, mates.len() + 1);
                let mut left = amount;
                let mut paid = Vec::new();
                for mate in mates {
                    let Ok((player, .., mut gold, _)) = players.get_mut(mate) else { continue };
                    let after = gold.amount().saturating_add(u64::from(part));
                    if writes.ground_gold(&mut vitals, &tasks, &pool, player.user.id, player.character.id, &mut gold, after, monster_gold) {
                        left -= part;
                        paid.push((mate, part));
                    }
                }
                let Ok((player, client, .., mut gold, _)) = players.get_mut(entity) else { continue };
                let after = gold.amount().saturating_add(u64::from(left));
                if !writes.ground_gold(
                    &mut vitals, &tasks, &pool, player.user.id, player.character.id, &mut gold, after, monster_gold,
                ) {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotBePicked));
                    continue;
                }
                drop.claimed = true;
                cmd.entity(pickup.parameter.target).despawn();
                client.send(PerformActionResponse::Do(DoActionResponseCode::Success));
                if !paid.is_empty() {
                    paid.push((entity, left));
                }
                for (member, amount) in paid {
                    let part = Item { type_data: ItemTypeData::Gold { amount }, ..drop.item };
                    parties.tell_loot(member, &part, |member| {
                        let (player, client, .., object) = players.get(member).ok()?;
                        (player.character.state == SpawningState::Finished).then_some((client, object.unique_id))
                    });
                }
                continue;
            }

            let mut finder = Some(entity);
            let received = if let Some(party) = drop.shared_party.filter(|&party| parties.active_loot_party(party)) {
                if parties.loot_party(entity) != Some(party) {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::CannotBePicked));
                    continue;
                }
                let origin = *stands;
                let recipient = parties.assign_shared_item(party, |member| {
                    let Ok((player, recipient, recipient_position, health, mut inventory, _, _)) = players.get_mut(member)
                    else { return false };
                    player.character.state == SpawningState::Finished
                        && !health.is_dead()
                        && !inventory.busy()
                        && crate::game::party::in_range(&origin, recipient_position)
                        && receive_pickup(recipient, &mut inventory, drop.item)
                });
                if let Some(recipient) = recipient {
                    parties.tell_loot(recipient, &drop.item, |member| {
                        let (player, client, .., object) = players.get(member).ok()?;
                        (player.character.state == SpawningState::Finished).then_some((client, object.unique_id))
                    });
                }
                finder = recipient;
                recipient.is_some()
            } else {
                receive_pickup(client, &mut inventory, drop.item)
            };
            if received {
                let news = finder.and_then(|finder| players.get(finder).ok())
                    .and_then(|(player, ..)| crate::game::announcements::found(&drop, released, &player.character.name, position));
                if let Some(news) = news {
                    cmd.write_message(news);
                }
                drop.claimed = true;
                cmd.entity(pickup.parameter.target).despawn();
            } else {
                cmd.entity(entity).remove::<PickingUp>().try_insert(Idle);
                client.send(InventoryOperationResult::Failure(InventoryOperationError::InventoryFull));
            }
            client.send(PerformActionResponse::Stop(PerformActionError::Completed));
            pickup.answered = true;
        }
    }
}

/// Matches the owner UID in the drop's spawn packet. Party shares have no
/// personal owner. The party check covers them while that party exists.
/// Gold always has an owner, but item sharing lets the killer's party take it.
pub(crate) fn may_pick_up(drop: &drop::Drop, entity: Entity, player: &GameEntity, character: u32, parties: &Parties) -> bool {
    let Some(owner) = drop.owner else { return true };
    drop.owned_by(player, character)
        || (matches!(drop.item.type_data, ItemTypeData::Gold { .. })
            && parties.loot_party(entity).is_some_and(|party| parties.loot_party(owner.0) == Some(party)))
}

/// Manual and pet pickup both reach this after journal objectives, specialty
/// sacks and transport cargo have been routed to their own handlers.
pub(crate) fn allows_bag_pickup(
    item: &Item,
    season: Option<&crate::game::events::seasonal::Seasonal>,
    claims: Option<&crate::game::events::claims::Claims>,
) -> bool {
    !crate::game::quest::is_quest_item(item)
        || crate::game::events::is_carnival_rubber(item)
        || crate::game::treasure_boxes::is_key(item)
        || season.is_some_and(|s| s.accepts(item, claims))
}

pub(crate) fn receive_pickup(client: &Client, inventory: &mut PlayerInventory, item: Item) -> bool {
    let Some(stacks) = inventory.add_pickup(item) else { return false };
    crate::chat::web::picked(client,&item);
    for (slot, stack) in stacks {
        let content = crate::game::chest::build_item_content_data(&stack);
        tracing::info!(slot = u8::from(slot), item = content.res_id, total = stack.stack_size(), "B034 pickup");
        client.send(InventoryOperationResult::success_gain_item(slot.into(), content));
    }
    true
}

// A state transition, death or invalid target can remove a drawn bow before release.
pub(crate) fn cancel_draw(
    event: On<bevy::ecs::lifecycle::Discard, PerformingSkill>,
    actions: Query<&PerformingSkill>,
    collector: Res<SynchronizationCollector>,
) {
    if let Some(instance) = actions.get(event.entity).ok().and_then(|a| a.pending_release) {
        collector.send_update(Update::update_all(
            event.entity,
            SkillRelease::Failure { error: 0, instance },
        ));
        tracing::info!(instance, "B071 attack interrupted");
    }
}

pub(crate) fn action(
    origins: Query<&crate::comp::monster::SpawnedBy>,
    combatants: Query<(Entity, &GameEntity, &Position), (
        Or<(With<crate::comp::player::Player>, With<crate::game::companions::CombatPet>)>,
        Without<Dead>, Without<Recovery>, With<Health>,
    )>,
    mut players: Query<&mut crate::comp::player::Player>,
    mut query: Query<
        (
            Entity,
            &GameEntity,
            &mut PerformingSkill,
            Option<&mut Mana>,
            &mut Health,
            &Position,
            Option<&Monster>,
            Option<&Leveled>,
            Option<&StatPoints>,
            Option<&MasteryKnowledge>,
            Option<&ActiveStatusEffects>,
            Option<&mut GoalTracker>,
            Option<&Client>,
            Option<&mut crate::game::spawn::RatCombo>,
        ),
        Without<Dead>,
    >,
    visibility: Query<&crate::comp::visibility::Visibility>,
    fighters: crate::game::free_pvp::Fighters,
    nav: Res<Navmesh>,
    target_query: Query<
        (
            &GameEntity,
            &Position,
            Option<&Monster>,
            Option<&Leveled>,
            Option<&StatPoints>,
            Option<&MasteryKnowledge>,
            Option<&ActiveStatusEffects>,
        ),
        (With<Health>, Without<Dead>, Without<Recovery>),
    >,
    mut inventories: Query<&mut PlayerInventory>,
    collector: Res<SynchronizationCollector>,
    time: Res<Time>,
    attack_instance_counter: Res<ActionIdCounter>,
    mut cmd: Commands,
) {
    let delta = time.delta();
    for (
        entity,
        game_entity,
        mut action,
        mut mana,
        mut health,
        position,
        monster_opt,
        attacker_level,
        attacker_stats,
        attacker_masteries,
        attacker_status,
        mut goal_tracker,
        client,
        mut combo,
    ) in query.iter_mut()
    {
        let transformed = players.contains(entity)
            && attacker_status.is_some_and(|status| crate::game::disguise::forbids(status, action.parameter.skill));
        if health.is_dead() || transformed || attacker_status.is_some_and(ActiveStatusEffects::is_action_blocked) {
            if let Some(client) = client {
                client.send(PerformActionResponse::Stop(PerformActionError::Completed));
            }
            // A monster without a goal gives up and walks home to heal.
            if let Some(goal) = goal_tracker.as_deref_mut().filter(|_| health.is_dead() || players.contains(entity)) {
                goal.reset();
            }
            cmd.entity(entity).try_remove::<PerformingSkill>();
            if !health.is_dead() {
                cmd.entity(entity).try_insert(Idle);
            }
            continue;
        }
        let monster = monster_opt.is_some();
        let Some(target) = action.parameter.target.entity() else {
            if let Some(client) = client {
                client.reject_action(PerformActionError::InvalidTarget);
            }
            if let Some(goal) = goal_tracker.as_deref_mut() {
                goal.reset();
            }
            cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
            continue;
        };
        if !action.timer.tick(delta).just_finished() {
            continue;
        }
        let Ok((
            target_entity,
            target_pos,
            target_monster_opt,
            _, _, _, victim_status,
        )) = target_query.get(target)
        else {
            // The action timer has elapsed. A newer command must not receive the old stop.
            let still_targeting_dead = goal_tracker
                .as_deref()
                .is_some_and(|g| g.attack_target() == Some(target));
            if still_targeting_dead {
                if let Some(client) = client {
                    tracing::info!(source = game_entity.unique_id, skill = action.parameter.skill.ref_id, "B074 recovery complete");
                    client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                }
                if let Some(goal) = goal_tracker.as_deref_mut() {
                    goal.reset();
                }
            }
            cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
            continue;
        };
        if !fighters.allowed(entity, target) {
            if let Some(client) = client {
                client.reject_action(PerformActionError::InvalidTarget);
            }
            if let Some(goal) = goal_tracker.as_deref_mut() {
                goal.reset();
            }
            cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
            continue;
        }
        let target_monster = target_monster_opt.is_some();
        let skill = action.parameter.skill;
        let wild = monster && client.is_none() && combo.is_none()
            && origins.get(entity).is_ok_and(monster_support::wild);
        if wild && action.progress == SkillProgressState::Preparation {
            if goal_tracker.as_deref().is_some_and(|g| !g.ready(skill.ref_id, time.elapsed())) {
                cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                continue;
            }
            if let Some(kind) = monster_support::kind(skill) {
                if !position.distance_to(target_pos).is_finite() || is_town(position.location().region())
                    || is_town(target_pos.location().region()) {
                    cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                    continue;
                }
                cmd.run_system_cached_with(monster_support::release, (entity, skill, kind));
                if let Some(goal) = goal_tracker.as_deref_mut() {
                    goal.released(skill, time.elapsed());
                }
                let ms = u64::from(skill.timings.cast_time) + skill.timings.duration.max(0) as u64;
                let pace = attacker_status.map_or(1.0, |s| s.bad_status.speed_share());
                let delay = super::chain::recovery_ms(skill.ref_id, false, ms);
                action.progress = SkillProgressState::Execution;
                action.timer = Timer::new(Duration::from_millis((delay as f64 / f64::from(pace)).round() as u64), TimerMode::Once);
                continue;
            }
        }
        let prepared = client.is_some() && skill.mastery.is_some() && skill.timings.is_drawn();
        let cost = Cost::for_attack(skill, client.is_some()).reduced(attacker_status, skill);
        loop {
            let Some(next) = action.progress.next() else {
                let still_targeting = goal_tracker
                    .as_deref()
                    .is_none_or(|g| g.attack_target() == Some(target));
                let follow_up = skill.next_in_chain.filter(|_| still_targeting)
                    .and_then(|id| WorldData::skills().find_id(id.into()))
                    .and_then(|link| super::chain::advance(action.chain_depth, skill.group, link.group)
                        .map(|depth| (link, depth)));
                if let Some((link, depth)) = follow_up {
                    *action = PerformingSkill::new(SkillParameter::new(action.parameter.target, link));
                    action.chain_depth = depth;
                    break;
                }
                cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                break;
            };

            if next == SkillProgressState::Casting {
                if let Some(left) = players.get(entity).ok().and_then(|p| p.timers.swing_remaining(time.elapsed())) {
                    action.timer = Timer::new(left, TimerMode::Once);
                    break;
                }
            }

            // Arrows or bolts in the bag count as soon as the off-hand runs short.
            if let Some(client) = client.filter(|_| {
                matches!(next, SkillProgressState::Casting | SkillProgressState::Execution)
                    && inventories.get(entity).is_ok_and(|bag| cost.wants_reload(bag) && check_hands(skill, bag).is_ok())
            }) {
                if let Some(update) = inventories.get_mut(entity).ok().and_then(|mut bag| {
                    let used = bag.get_equipment_item(EquipmentSlot::SecondaryWeapon).copied();
                    cost.reload(&mut bag, used.as_ref())
                }) {
                    client.send(update);
                }
            }

            let inventory = inventories.get(entity).ok();
            if matches!(next, SkillProgressState::Casting | SkillProgressState::Execution) {
                // Check both before announcing a draw and at release. A save
                // or exchange can start during preparation. Reject before
                // spending MP, HP or ammo, and stop auto-attack retries.
                if inventory.is_some_and(|bag| bag.exchange_held || bag.market_held || (cost.uses_ammo() && bag.busy())) {
                    if let Some(client) = client {
                        client.send(PerformActionResponse::Stop(PerformActionError::Completed));
                    }
                    if let Some(goal) = goal_tracker.as_deref_mut() {
                        goal.reset();
                    }
                    cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                    break;
                }
                // A weapon may have changed or broken while drawing or chasing.
                if let Some(client) = client {
                    let ready = inventory.ok_or(PerformActionError::InvalidWeapon)
                        .and_then(|bag| check_hands(skill, bag))
                        .and_then(|_| cost.check(&health, mana.as_deref(), inventory));
                    if let Err(reason) = ready {
                        client.reject_action(reason);
                        if let Some(goal) = goal_tracker.as_deref_mut() {
                            goal.reset();
                        }
                        cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                        break;
                    }
                }
                let weapon = inventory.and_then(|inv| inv.get_equipment_item(EquipmentSlot::Weapon));
                let range =
                    crate::game::training::attack_reach(attacker_status, skill, weapon.map(|item| item.reference)) + 20.0;
                let monster_combat = monster || target_monster;
                let aim = fighters.aim(target, position, target_pos);
                let distance_squared = position.distance_on_map(target_pos, aim);
                let in_town = monster_combat
                    && (is_town(position.location().region()) || is_town(target_pos.location().region()));
                // Check reach before B070. After a player starts a draw on a
                // monster, ordinary movement must not restart its animation.
                // Keep the same instance only while the target is still in view.
                let outside_reach = distance_squared > range * range;
                let player_vs_monster = target_monster && client.is_some() && players.contains(entity);
                let locked = outside_reach && player_vs_monster && action.pending_release.is_some()
                    && visibility.get(entity).is_ok_and(|view| {
                        distance_squared < view.visibility_radius.powi(2)
                            && view.entities_in_radius.contains(&EntityReference(target, *target_entity))
                    })
                    && !nav.separated(position, target_pos);
                if locked && !in_town {
                    tracing::info!(instance = ?action.pending_release, skill = skill.ref_id,
                        distance = distance_squared.sqrt(), range, "monster moved beyond reach during draw");
                }
                if in_town || (outside_reach && !locked) {
                    // Before the draw, a swing timer can hold the player while
                    // the monster walks away. Keep the command and close the gap.
                    let can_pursue = player_vs_monster && next == SkillProgressState::Casting
                        && distance_squared.is_finite() && !in_town && action.chain_depth == 0 && goal_tracker.is_some();
                    if let Some(client) = client.filter(|_| !can_pursue) {
                        if let Some(goal) = goal_tracker.as_deref_mut() {
                            goal.reset();
                        }
                        client.reject_action(PerformActionError::InvalidDistance);
                    }
                    cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                    break;
                }
            }

            if matches!(next,SkillProgressState::Casting|SkillProgressState::Execution)
                && action.chain_depth == 0 && skill.mastery.is_some() && players.get(entity).is_ok_and(|p|p.timers.blocked(skill.group,time.elapsed())){
                if let Some(client)=client{client.reject_action(PerformActionError::Cooldown);}
                if let Some(goal)=goal_tracker.as_deref_mut(){goal.reset();}
                cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                break;
            }
            if next == SkillProgressState::Casting {
                // The target can get up while the player walks to it or during the
                // wind-up. Only the first is checked: once begun, the blow lands.
                if client.is_some() && action.chain_depth == 0 && needs_fallen_target(skill)
                    && !victim_status.is_some_and(|status| status.bad_status.has(silkroad_game_base::BadStatusType::KnockDown))
                {
                    if let Some(client) = client {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    if let Some(goal) = goal_tracker.as_deref_mut() {
                        goal.switch_goal(AgentGoal::attacking(target));
                    }
                    cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                    break;
                }
                if skill.directed_damage().is_none() && !action
                    .parameter
                    .skill
                    .params
                    .iter()
                    .any(|param| matches!(param, SkillParam::Attack { .. }))
                {
                    if let Some(client) = client {
                        client.reject_action(PerformActionError::InvalidTarget);
                    }
                    if let Some(goal) = goal_tracker.as_deref_mut() {
                        goal.switch_goal(AgentGoal::attacking(target));
                    }
                    cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                    break;
                }
                if prepared {
                    // The hands and all costs have been checked before announcing the draw.
                    let instance = attack_instance_counter.next();
                    let delay = skill.timings.preparation_time.saturating_add(skill.timings.cast_time);
                    action.pending_release = Some(instance);
                    action.progress = next;
                    action.timer = Timer::new(Duration::from_millis(delay.into()), TimerMode::Once);
                    collector.send_update(Update::update_all(
                        entity,
                        PerformActionUpdate::success(
                            skill.ref_id,
                            game_entity.unique_id,
                            target_entity.unique_id,
                            instance,
                            ActionType::None,
                        ),
                    ));
                    tracing::info!(
                        instance,
                        skill = skill.ref_id,
                        source = game_entity.unique_id,
                        target = target_entity.unique_id,
                        delay,
                        "B070 prepared attack"
                    );
                    break;
                }
                action.progress = next;
                continue;
            }

            if next == SkillProgressState::Execution {
                // Only borrow the inventory mutably for shots that spend ammunition.
                let mut bag = if cost.uses_ammo() { inventories.get_mut(entity).ok() } else { None };
                let used = bag.as_deref().and_then(|bag| bag.get_equipment_item(EquipmentSlot::SecondaryWeapon)).copied();
                match cost.pay(&mut health, mana.as_deref_mut(), bag.as_deref_mut()) {
                    Ok(Some(remaining)) => {
                        if let Some(client) = client {
                            client.send(silkroad_protocol::inventory::AmmunitionUpdate { remaining });
                            if let Some(update) = bag.as_deref_mut().and_then(|bag| cost.reload(bag, used.as_ref())) {
                                client.send(update);
                            }
                            tracing::info!(source = game_entity.unique_id, remaining, "3201 ammunition");
                        }
                    },
                    Ok(None) => {},
                    Err(reason) => {
                        if let Some(client) = client {
                            client.reject_action(reason);
                        }
                        if let Some(goal) = goal_tracker.as_deref_mut() {
                            goal.reset();
                        }
                        cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
                        break;
                    },
                }
            }

            let step_ms = next.get_time_for(action.parameter.skill).unwrap_or(0) as u64;
            action.progress = next;

            if next == SkillProgressState::Execution {
                let inventory = inventories.get(entity).ok();
                if let Some(goal) = goal_tracker.as_deref_mut().filter(|_| client.is_some()) {
                    goal.finish_attack(target, skill.ref_id);
                }

                // Read official Silkroad `mc` (Multi-Hit Count) from RefSkill params (e.g. SKILL_CH_SWORD_BASE_01 = 2 hits,
                // SKILL_EU_AXE_BASE_01 = 2 hits, SKILL_EU_DAGGER_BASE_01 = 2 hits) so 2nd/3rd swings play sound & deal damage.
                let hit_count = hit_count(action.parameter.skill);
                if wild {
                    if let Some(goal) = goal_tracker.as_deref_mut() {
                        goal.released(skill, time.elapsed());
                    }
                }
                if let Some(combo) = combo.as_deref_mut() {
                    combo.executed(skill.ref_id);
                }
                if action.chain_depth == 0 && skill.mastery.is_some(){
                    if let Ok(mut player)=players.get_mut(entity){
                        // The client counts from B070 (00DCF190, 0086BA80), which comes before the wind-up.
                        let passed = if prepared { skill.timings.preparation_time.saturating_add(skill.timings.cast_time) } else { 0 };
                        let left = |ms: u32| ms.saturating_sub(passed);
                        player.timers.cast(skill.group,left(skill.timings.cooldown),left(skill.timings.next_delay),time.elapsed());
                    }
                }
                let instance = action.pending_release.take().unwrap_or_else(|| attack_instance_counter.next());
                let primary = EntityReference(target,*target_entity);
                let mut victims = Vec::new();
                if client.is_some() && (target_monster || fighters.is_player(target)) {
                    if let (Some(area),Ok(visible)) = (super::area::Area::from_params(&skill.params), visibility.get(entity)) {
                        for reference in &visible.entities_in_radius {
                            if reference.0 == target || reference.0 == entity { continue; }
                            let Ok((identity,pos,mob,..)) = target_query.get(reference.0) else { continue; };
                            if if mob.is_some() { fighters.spares(entity, reference.0) } else { !fighters.splash_allowed(entity, reference.0) } { continue; }
                            if *identity != reference.1 || pos.copy_number() != position.copy_number() || is_town(pos.location().region()) { continue; }
                            if let Some(score) = area.score(position.location().0, target_pos.location().0, pos.location().0) {
                                if nav.clear_segment(position, pos, |_| true) {
                                    victims.push((score,*reference,area.multiplier));
                                }
                            }
                        }
                        victims.sort_by(|x,y| x.0.total_cmp(&y.0).then(x.1.1.unique_id.cmp(&y.1.1.unique_id)));
                        victims.truncate(area.limit);
                    }
                }
                if monster && (fighters.is_player(target) || combatants.contains(target)) {
                    if let Some(area) = super::area::Area::from_params(&skill.params) {
                        for (other, id, pos) in &combatants {
                            if other == target || pos.copy_number() != position.copy_number()
                                || is_town(pos.location().region()) || !fighters.allowed(entity, other) { continue; }
                            if let Some(score) = area.score(position.location().0, target_pos.location().0, pos.location().0) {
                                if nav.clear_segment(position, pos, |_| true) {
                                    victims.push((score, EntityReference(other, *id), area.multiplier));
                                }
                            }
                        }
                        victims.sort_by(|x,y| x.0.total_cmp(&y.0).then(x.1.1.unique_id.cmp(&y.1.1.unique_id)));
                        victims.truncate(area.limit);
                    }
                }
                // Secondary events stage damage before the primary flushes one wire packet.
                for (_,victim,percent) in victims.into_iter().chain(std::iter::once((0.,primary,100))) {
                    let Ok((target_entity,_,target_monster_opt,target_level,target_stats,target_masteries,target_status)) =
                        target_query.get(victim.0) else { continue; };
                    // A structure defends itself with the values of its own row.
                    let wall = (fighters.structure(victim.0).is_some() || fighters.is_stone(victim.0)).then(common);
                    let target_monster_opt = target_monster_opt.or(wall.as_ref());
                    let target_inventory = inventories.get(victim.0).ok();
                    let mut hits = Vec::with_capacity(hit_count);
                    let mut threat_pct = 100u64;
                    for _ in 0..hit_count {
                        let hit = compute_combat_damage(
                            game_entity,
                            action.parameter.skill,
                            inventory,
                            monster_opt,
                            attacker_level,
                            attacker_stats,
                            attacker_masteries,
                            attacker_status,
                            target_entity,
                            target_monster_opt,
                            target_level,
                            target_stats,
                            target_inventory,
                            target_masteries,
                            target_status,
                        );
                        threat_pct = hit.threat_pct;
                        hits.push(DamageHitInstance {
                            amount: (u64::from(hit.amount) * u64::from(percent) / 100) as u32,
                            is_crit: hit.is_crit,
                            is_blocked: hit.is_blocked,
                            is_knockdown: hit.is_knockdown,
                            is_knockback: hit.is_knockback,
                        });
                    }
                    cmd.write_message(DamageReceiveEvent {
                        primary,
                        source: EntityReference(entity, *game_entity),
                        target: victim,
                        attack: SkillDefinition { skill, instance, prepared, origin: crate::event::DamageOrigin::Direct },
                        hits,
                        threat_pct,
                    });
                }
                // Account for both cast_time and swing duration while guarding against 0ms machine-gun swings.
                let cast_ms = if prepared {
                    0
                } else {
                    u64::from(skill.timings.cast_time)
                };
                let exec_ms = super::chain::recovery_ms(
                    skill.ref_id, skill.next_in_chain.is_some(), cast_ms.saturating_add(step_ms),
                );
                // "Movement speed and attack speed will decrease": Frostbite and Dull.
                let pace = attacker_status.map_or(1.0, |status| status.bad_status.speed_share());
                let exec_ms = (exec_ms as f64 / f64::from(pace)).round() as u64;
                action.timer = Timer::new(Duration::from_millis(exec_ms), TimerMode::Once);
                if let Ok(mut player) = players.get_mut(entity) {
                    player.timers.swing(Duration::from_millis(exec_ms), time.elapsed());
                }
                break;
            }

            if step_ms > 0 {
                action.timer = Timer::new(Duration::from_millis(step_ms), TimerMode::Once);
                break;
            }
        }
    }
}

// The final att operand is often zero for wizard spells. The second
// operand scales each hit, including sub-100% hits in a chain.
fn attack_profile(kind:u32,coefficient:u32)->(bool,u32){
    (matches!(kind,8..=10),if coefficient==0 {100} else {coefficient})
}
#[test]
fn physical_and_magical_scaling(){
    assert_eq!(attack_profile(5,46),(false,46));
    assert_eq!(attack_profile(6,84),(false,84));
    assert_eq!(attack_profile(8,44),(true,44));
    assert_eq!(attack_profile(10,167),(true,167));
}
pub(crate) fn hit_count(skill: &silkroad_data::skilldata::RefSkillData) -> usize {
    let hits = skill.params.iter().find_map(|p| match *p {
        SkillParam::Chain { unknown, .. } if unknown > 1 => Some(unknown.min(8) as usize),
        _ => None,
    });
    hits.unwrap_or(1)
}

/// Several attacks hit harder while the target lies on the ground. The client
/// prints `da` as "Down-attack damage %d%% Increase". Skills without a bonus
/// carry 100, so 150 is read as one and a half times and not as 150 more.
fn down_attack_factor(skill: &silkroad_data::skilldata::RefSkillData, target: Option<&ActiveStatusEffects>) -> f32 {
    if !target.is_some_and(|status| status.bad_status.has(silkroad_game_base::BadStatusType::KnockDown)) {
        return 1.0;
    }
    skill.params.iter().find_map(|p| match *p {
        SkillParam::DownAttack(percent) => Some(f32::from(percent.max(100)) / 100.0),
        _ => None,
    }).unwrap_or(1.0)
}

/// Some blows are harder against a target that is bound, asleep, stunned, dull
/// or cursed (`atca`). One state is enough, and more do not add up.
fn weakened_target_factor(skill: &silkroad_data::skilldata::RefSkillData, target: Option<&ActiveStatusEffects>) -> f32 {
    let states = target.map_or(0, |status| status.bad_status.bitmask_u32());
    skill.params.iter().find_map(|p| match *p {
        SkillParam::AgainstStates { mask, percent } if states & mask != 0 => Some(1.0 + percent as f32 / 100.0),
        _ => None,
    }).unwrap_or(1.0)
}

struct ComputedHit {
    amount: u32,
    is_crit: bool,
    is_blocked: bool,
    is_knockdown: bool,
    is_knockback: bool,
    threat_pct: u64,
}

/// Something without a rarity of its own.
fn common() -> Monster {
    Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) }
}

/// Roll against the pet model, not the owner's armour or level.
pub(crate) fn hit_pet(
    source: &GameEntity,
    monster: &Monster,
    skill: &silkroad_data::skilldata::RefSkillData,
    target: &GameEntity,
) -> DamageHitInstance {
    let pet = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
    let hit = compute_combat_damage(
        source, skill, None, Some(monster), None, None, None, None,
        target, Some(&pet), None, None, None, None, None,
    );
    DamageHitInstance {
        amount: hit.amount,
        is_crit: hit.is_crit,
        is_blocked: hit.is_blocked,
        is_knockdown: false,
        is_knockback: false,
    }
}

/// The hits of an attack pet. It strikes like a common monster of its level.
pub(crate) fn companion_hits(
    pet: &GameEntity,
    skill: &silkroad_data::skilldata::RefSkillData,
    target: &GameEntity,
    monster: &Monster,
    status: Option<&ActiveStatusEffects>,
) -> (Vec<DamageHitInstance>, u64) {
    let strength = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
    let mut threat = 100;
    let hits = (0..hit_count(skill))
        .map(|_| {
            let hit = compute_combat_damage(
                pet, skill, None, Some(&strength), None, None, None, None,
                target, Some(monster), None, None, None, None, status,
            );
            threat = hit.threat_pct;
            DamageHitInstance {
                amount: hit.amount,
                is_crit: hit.is_crit,
                is_blocked: hit.is_blocked,
                // Hits of pets apply no states, so none may be shown.
                is_knockdown: false,
                is_knockback: false,
            }
        })
        .collect();
    (hits, threat)
}

type Planter<'a> = (&'a GameEntity, Option<&'a PlayerInventory>, Option<&'a Leveled>, Option<&'a StatPoints>,
                    Option<&'a MasteryKnowledge>, &'a ActiveStatusEffects);
type Stepper<'a> = (&'a GameEntity, Option<&'a Monster>, Option<&'a Leveled>, Option<&'a StatPoints>,
                    Option<&'a PlayerInventory>, Option<&'a MasteryKnowledge>, &'a ActiveStatusEffects);

/// The hit of a trap, as strong as its planter is when it goes off.
pub(crate) fn trap_hit(skill: &silkroad_data::skilldata::RefSkillData, planter: Planter, victim: Stepper) -> DamageHitInstance {
    let (source, source_bag, source_level, source_stats, source_masteries, source_status) = planter;
    let (target, monster, level, stats, bag, masteries, status) = victim;
    let hit = compute_combat_damage(
        source, skill, source_bag, None, source_level, source_stats, source_masteries, Some(source_status),
        target, monster, level, stats, bag, masteries, Some(status),
    );
    // The damage travels without a hit of its own, so nobody can be thrown.
    DamageHitInstance { amount: hit.amount, is_crit: hit.is_crit, is_blocked: hit.is_blocked, is_knockdown: false, is_knockback: false }
}

/// Bit 1 of `reqc`: only the attacks of the sword on somebody who lies on the ground have it.
fn needs_fallen_target(skill: &RefSkillData) -> bool {
    skill.params.iter().any(|param| matches!(param, SkillParam::RequiredState(bits) if bits & 1 != 0))
}

#[allow(clippy::too_many_arguments)]
fn compute_combat_damage(
    attacker_entity: &GameEntity,
    skill: &silkroad_data::skilldata::RefSkillData,
    attacker_inventory: Option<&PlayerInventory>,
    attacker_monster: Option<&Monster>,
    attacker_level: Option<&Leveled>,
    attacker_stats: Option<&StatPoints>,
    attacker_masteries: Option<&MasteryKnowledge>,
    attacker_status: Option<&ActiveStatusEffects>,
    target_entity: &GameEntity,
    target_monster: Option<&Monster>,
    target_level: Option<&Leveled>,
    target_stats: Option<&StatPoints>,
    target_inventory: Option<&PlayerInventory>,
    target_masteries: Option<&MasteryKnowledge>,
    target_status: Option<&ActiveStatusEffects>,
) -> ComputedHit {
    let mut rng = rand::rng();
    if let Some(amount) = skill.directed_damage() {
        let amount = amount.saturating_add(crate::game::training::drain(attacker_status, skill));
        return ComputedHit {
            amount, is_crit: false, is_blocked: false, is_knockdown: false,
            is_knockback: false, threat_pct: 100,
        };
    }
    let (kind, coefficient, skill_min, skill_max) = skill
        .params
        .iter()
        .find_map(|p| match *p {
            SkillParam::Attack { kind, phys, min, max, .. } => Some((kind, phys, min, max)),
            _ => None,
        })
        .unwrap_or((5, 100, 0, 0));

    let mut threat_pct: u64 = 100;
    let mut kd_chance = 0u8;
    let mut kb_chance = 0u8;
    for param in &skill.params {
        match *param {
            SkillParam::IncreaseTaunt { aggro_percent, .. } => {
                threat_pct = threat_pct.saturating_add(u64::from(aggro_percent));
            },
            SkillParam::Knockdown { chance, .. } => kd_chance = kd_chance.max(chance),
            SkillParam::Knockback { chance, .. } => kb_chance = kb_chance.max(chance),
            _ => {},
        }
    }

    let (is_magical,desc_pct)=attack_profile(kind,coefficient);

    // 1. Target defensive profile (Player RE-verified stats vs Monster Media.pk2 stats)
    let (target_lvl, target_def, target_abs, target_parry, target_block) = if let Some(mob) = target_monster {
        let mob_def = WorldData::characters().find_id(target_entity.ref_id);
        let lvl = mob_def.map_or(1, |c| c.level);
        let rarity_mult = match mob.rarity.kind() {
            EntityRarityType::Champion => 1.15,
            EntityRarityType::Giant => 1.25,
            EntityRarityType::Elite => 1.20,
            EntityRarityType::Unique | EntityRarityType::Unique2 => 1.45,
            _ => 1.0,
        };
        let base_def = mob_def
            .map(|c| {
                let d = if is_magical { c.mag_def } else { c.phy_def };
                if d > 0.0 {
                    d
                } else {
                    6.0 + f32::from(lvl) * 3.0
                }
            })
            .unwrap_or(6.0 + f32::from(lvl) * 3.0);
        let parry = mob_def
            .map(|c| if c.parry_rate > 0.0 { c.parry_rate } else { 10.0 + f32::from(lvl) })
            .unwrap_or(10.0 + f32::from(lvl));
        let t_mods = target_status
            .map(ActiveStatusEffects::aggregate_modifiers)
            .unwrap_or_default();
        let def_pct = if is_magical { t_mods.mag_def_pct } else { t_mods.phy_def_pct };
        let def_flat = if is_magical { t_mods.mag_def_flat } else { t_mods.phy_def_flat };
        let curse = if is_magical { t_mods.mag_def_curse } else { t_mods.phy_def_curse };
        let eff_def = cursed_defense(((base_def * rarity_mult + def_flat) * (1.0 + def_pct / 100.0)).max(0.0), curse);
        let eff_parry = ((parry + t_mods.parry_rate_flat) * (1.0 + t_mods.parry_rate_pct / 100.0)).max(1.0);
        (i32::from(lvl), eff_def, 0.0f32, eff_parry, 0.0f32)
    } else {
        let lvl = target_level.map_or(1, Leveled::current_level);
        if let Some(stats) = target_stats {
            let computed =
                compute_player_combat_stats(lvl, stats, target_inventory, target_masteries, target_status);
            let def = if is_magical { computed.mag_def } else { computed.phy_def };
            let abs = if is_magical { computed.mag_abs } else { computed.phy_abs };
            (i32::from(lvl), def, abs, computed.parry_rate, computed.block_ratio)
        } else {
            (i32::from(lvl), 10.0 + f32::from(lvl) * 2.0, 0.0, 10.0 + f32::from(lvl), 0.0)
        }
    };

    // Shield block roll (Physical & Magical block check against target shield BR)
    let evade_block = attacker_status.map_or(0, |s| s.equipment.evade_block).min(100);
    let target_block = target_block * (1. - f32::from(evade_block) / 100.);
    if target_block > 0.0 && rng.random_range(0.0f32..100.0f32) < target_block.clamp(0.0, 75.0) {
        return ComputedHit {
            amount: 0,
            is_crit: false,
            is_blocked: true,
            is_knockdown: false,
            is_knockback: false,
            threat_pct,
        };
    }

    // 2. Attacker offensive profile (RE-verified 0x005B4960 + 0x00495670 / 0x00495B30)
    let (attacker_lvl, rolled_v, skill_flat_add, balance, crit_ratio, is_berserk, berserk_bonus) =
        if let Some(mob) = attacker_monster {
            let mob_def = WorldData::characters().find_id(attacker_entity.ref_id);
            let lvl = mob_def.map_or(1, |c| c.level);
            let rarity_mult = match mob.rarity.kind() {
                EntityRarityType::Champion => 1.35,
                EntityRarityType::Giant => 1.70,
                EntityRarityType::Elite => 1.50,
                EntityRarityType::Unique | EntityRarityType::Unique2 => 2.20,
                _ => 1.0,
            };
            let lvl_f = f32::from(lvl);
            let min_atk = (12.0 + lvl_f * 6.0 + lvl_f * lvl_f * 0.12) * rarity_mult;
            let max_atk = min_atk * 1.25;
            let hit_rate = mob_def
                .map(|c| if c.hit_rate > 0.0 { c.hit_rate } else { 10.0 + lvl_f })
                .unwrap_or(10.0 + lvl_f);
            let a_mods = attacker_status
                .map(ActiveStatusEffects::aggregate_modifiers)
                .unwrap_or_default();
            let hit_rate = ((hit_rate + a_mods.hit_rate_flat) * (1.0 + a_mods.hit_rate_pct / 100.0)).max(1.0);
            let ratio = calc_attack_parry_ratio(hit_rate, target_parry, i32::from(lvl), target_lvl);
            let atk_pct = if is_magical { a_mods.mag_atk_pct } else { a_mods.phy_atk_pct };
            let atk_flat = if is_magical { a_mods.mag_atk_flat } else { a_mods.phy_atk_flat };
            let rolled = (min_atk + (max_atk - min_atk) * ratio + atk_flat) * (1.0 + atk_pct / 100.0).max(0.1);
            (i32::from(lvl), rolled, 0u32, 0.85f32, 3.0 + a_mods.crit_flat, false, 0.0f32)
        } else {
            let lvl = attacker_level.map_or(1, Leveled::current_level);
            let default_stats = StatPoints::new(silkroad_game_base::Stats::new_preallocated(20, 20), 0);
            let stats = attacker_stats.unwrap_or(&default_stats);
            let effective = crate::game::combat_stats::effective_stats(stats, attacker_inventory, attacker_status);
            let computed = compute_player_combat_stats(
                lvl,
                stats,
                attacker_inventory,
                attacker_masteries,
                attacker_status,
            );

            let (atk_min, atk_max, bal) = if is_magical {
                (
                    computed.mag_atk_min,
                    computed.mag_atk_max,
                    calc_mag_int_balance(true, lvl, i32::from(effective.intelligence())),
                )
            } else {
                (
                    computed.phy_atk_min,
                    computed.phy_atk_max,
                    calc_phy_str_balance(true, lvl, i32::from(effective.strength())),
                )
            };

            let hit_rate = computed.hit_rate + crate::game::training::hit_rate(attacker_status, skill);
            let ratio = calc_attack_parry_ratio(hit_rate, target_parry, i32::from(lvl), target_lvl);
            let jitter = rng.random_range(0.95f32..=1.05f32);
            let passive = attacker_status.map_or(0.0, |s| crate::game::passive::attack_bonus(s, skill, is_magical));
            let mastery = crate::game::combat_stats::highest_mastery_level(attacker_masteries);
            let ambush = if is_magical { 0.0 } else { crate::game::training::ambush(attacker_status, skill) };
            let mut rolled = (atk_min + (atk_max - atk_min) * ratio + ambush) * jitter
                * silkroad_game_base::balance::passive_attack_factor(mastery, passive);

            // Add active Weapon Imbue bonus damage (Cold/Lightning/Fire)
            if let Some(imbue) = attacker_status.and_then(ActiveStatusEffects::active_imbue) {
                let imbue_bonus = if imbue.imbue_max > imbue.imbue_min {
                    rng.random_range(imbue.imbue_min..=imbue.imbue_max) as f32
                } else {
                    imbue.imbue_min as f32
                };
                rolled += imbue_bonus;
            }

            let flat = if skill_max > skill_min {
                rng.random_range(skill_min..=skill_max)
            } else {
                skill_min
            };
            let is_z = attacker_status.is_some_and(ActiveStatusEffects::is_berserk);
            let z_bonus = attacker_status
                .map(|s| s.aggregate_modifiers().berserk_bonus)
                .unwrap_or(0.0);

            (
                i32::from(lvl),
                rolled,
                flat,
                bal,
                computed.crit_ratio,
                is_z,
                z_bonus,
            )
        };

    // Physical-only critical roll (mirrors SR_GameServer.exe 0x00495670 vs 0x00495B30)
    let crit_ratio = crit_ratio
        + skill
            .params
            .iter()
            .filter_map(|p| match p {
                SkillParam::IncreaseCrit { amount, .. } => Some(f32::from(*amount)),
                _ => None,
            })
            .sum::<f32>();
    let evade_critical = target_status.map_or(0, |s| s.equipment.evade_critical).min(100);
    let trained = target_status.map_or(0.0, |s| s.aggregate_modifiers().critical_evasion);
    let crit_ratio = crit_ratio * (1. - ((f32::from(evade_critical) + trained) / 100.).min(1.));
    let is_crit = !is_magical && rng.random_range(0.0f32..100.0f32) < crit_ratio.clamp(0.0, 90.0);
    let mut flags = HIT_FLAG_NONE;
    if is_crit {
        flags |= HIT_FLAG_CRITICAL;
    }
    if is_berserk {
        flags |= HIT_FLAG_BERSERK;
    }
    if skill_flat_add > 0 {
        flags |= HIT_FLAG_SKILL_FLAT_ADD;
    }

    let target_def = if target_monster.is_some() {
        crate::game::devil::monster_defense(attacker_status, target_def)
    } else { target_def };
    let input = OrdinaryDamageInput {
        rolled_v,
        flags,
        skill_flat_add,
        target_def,
        target_abs: target_abs + f32::from(target_status.map_or(0, |s| s.equipment.absorb_pct)),
        desc_pct,
        attacker_level: attacker_lvl,
        target_level: target_lvl,
        attacker_balance: balance,
        berserk_bonus_p189: berserk_bonus,
        avatar_bonus_pct: f32::from(attacker_status.map_or(0, |s| s.equipment.damage_pct)),
        target_coeff: (1.0 + target_status.map_or(0.0, |s| s.aggregate_modifiers().damage_taken_pct) / 100.0)
            * (1.0 + attacker_status.map_or(0.0, |s| s.aggregate_modifiers().damage_dealt_pct) / 100.0).max(0.1)
            * down_attack_factor(skill, target_status)
            * weakened_target_factor(skill, target_status),
        ..Default::default()
    };

    let amount = if is_magical {
        calc_ordinary_magical_damage(&input)
    } else {
        calc_ordinary_physical_damage(&input)
    };
    let amount = if target_monster.is_some_and(|mob| {
        matches!(mob.rarity.kind(), EntityRarityType::Unique | EntityRarityType::Unique2)
    }) {
        let bonus = attacker_status.map_or(0, |s| s.equipment.unique_damage_pct);
        (u64::from(amount) * (100 + u64::from(bonus)) / 100).min(u64::from(u32::MAX)) as u32
    } else {
        amount
    };

    let amount = crate::game::academy::honor::damage(amount, attacker_status, target_status);
    let is_knockdown = kd_chance > 0 && rng.random_range(0u8..100) < kd_chance.min(100);
    let is_knockback = !is_knockdown && kb_chance > 0 && rng.random_range(0u8..100) < kb_chance.min(100);

    ComputedHit {
        amount,
        is_crit,
        is_blocked: false,
        is_knockdown,
        is_knockback,
        threat_pct,
    }
}

pub(crate) fn movement(
    companions: Option<Res<crate::game::companions::Companions>>,
    #[cfg(feature = "riding-horses")] mut rides: ResMut<crate::game::mounts::Rides>,
    settings: Res<crate::config::GameConfig>,
    mut query: Query<
        (Entity, &mut Position, &Agent, &mut Moving, &MovementState, Has<Monster>, Has<crate::game::companions::ambush::Raider>,
            Has<crate::game::jobs::caravans::Convoy>,
            Option<&Health>, Option<&mut GoalTracker>,
            Option<&ActiveStatusEffects>, Has<Player>, Option<&mut Refusals>, Option<&RandomStroll>),
        Without<Dead>,
    >,
    mut standing: Query<
        (Entity, &mut Position, &RandomStroll, Option<&Health>, Option<&ActiveStatusEffects>),
        (With<Monster>, Without<Dead>, Without<Moving>, Without<crate::game::jobs::caravans::Convoy>),
    >,
    mut space: Local<super::spacing::Space>,
    time: Res<Time>,
    mut cmd: Commands,
    navmesh: Res<Navmesh>,
    mut transitions: MessageWriter<StateTransitionEvent>,
) {
    let delta = time.delta_secs();
    // Keep original footprints for this tick as well as accepted steps. Two
    // mobs cannot swap through each other or claim the same gap in one tick.
    space.clear();
    for (entity, pos, _, _, _, monster, _, convoy, health, _, _, _, _, stroll) in query.iter() {
        if monster && !convoy && stroll.is_some() && !health.is_some_and(Health::is_dead) {
            space.reserve(entity.to_bits(), pos, pos.position());
        }
    }
    let enabled = |p: GlobalLocation| !settings.disabled_regions.contains(&p.region().id());
    for (entity, mut pos, stroll, health, status) in &mut standing {
        if health.is_some_and(Health::is_dead) {
            continue;
        }
        let id = entity.to_bits();
        // Shared spawn points, summons and external displacements. Do not
        // interrupt a skill, release a root, or change the monster's goal.
        if !space.free(id, &pos, pos.position()) && !status.is_some_and(ActiveStatusEffects::is_movement_blocked) {
            if let Some(end) = space.nearby(id, &pos, pos.position(), 6, &navmesh, |p| enabled(p) && stroll.in_pursuit_area(p)) {
                pos.move_to(end);
            }
        }
        space.reserve(id, &pos, pos.position());
    }
    for (entity, mut pos, agent, mut movement, speed_state, monster, raider, convoy, health, mut goal, status, is_player, mut refusals, stroll) in query.iter_mut() {
        if health.is_some_and(Health::is_dead) {
            cmd.entity(entity).try_remove::<Moving>();
            continue;
        }
        if status.is_some_and(ActiveStatusEffects::is_movement_blocked) {
            // Monsters resume their goal afterwards. Players have to click again.
            if is_player {
                pos.interrupt_route();
            }
            if let Some(mut goal) = goal.filter(|goal| is_player && goal.can_stop_movement()) {
                goal.reset();
            }
            transitions.write(StateTransitionEvent {
                entity,
                from: AgentState::Moving(movement.parameter),
                to: AgentState::Idle,
            });
            cmd.entity(entity).remove::<Moving>().try_insert(Idle);
            continue;
        }
        let speed = agent.get_speed_value(*speed_state.deref());
        #[cfg(feature = "riding-horses")]
        let speed = if monster { speed } else { rides.speed(entity).unwrap_or(speed) };
        let crowd = stroll.filter(|_| monster && !convoy && !is_player);
        let id = entity.to_bits();
        if let (Some(stroll), AgentMovementTarget::Location(end)) = (crowd, movement.parameter) {
            // Reserve close approach points. Leave distant pathfinding
            // waypoints (especially narrow dungeon doors) alone.
            if (pos.location().0 - end.to_location().0).magnitude2() <= 220. * 220. {
                let mut aim = end;
                if movement.is_changed() && !space.free(id, &pos, end) {
                    if let Some(free) = space.nearby(id, &pos, end, 2, &navmesh, |p| enabled(p) && stroll.in_pursuit_area(p)) {
                        if let Some(goal) = goal.as_deref_mut() {
                            goal.redirect_walk(end, free);
                        }
                        movement.parameter = AgentMovementTarget::Location(free);
                        aim = free;
                    }
                }
                space.destination(id, &pos, aim);
            }
        }
        let (mut next_location, mut target_y, mut heading, mut finished) = match movement.parameter {
            AgentMovementTarget::Location(location) => {
                let (next_loc, angle, done) = get_next_step(delta, pos.location(), speed, location.to_location());
                let cur_y = pos.position().0.y;
                let dest_y = location.0.y;
                let next_y = if done {
                    dest_y
                } else {
                    let total_dist = (location.to_location().0 - pos.location().0).magnitude();
                    let step_dist = (next_loc.0 - pos.location().0).magnitude();
                    if total_dist > 0.001 {
                        cur_y + (dest_y - cur_y) * (step_dist / total_dist).clamp(0.0, 1.0)
                    } else {
                        dest_y
                    }
                };
                (next_loc, Some(next_y), angle, done)
            },
            AgentMovementTarget::Direction(direction) => {
                let current_location_2d = pos.location().0;
                let direction_vec = Quaternion::from_angle_y(Deg(direction.0)) * Vector3::unit_x();
                let direction_vec = direction_vec.to_flat_vec2().normalize();
                let step_len = speed * delta;
                let movement_vec = direction_vec * step_len;
                // Periodically trigger Changed<Moving> without touching anything until the player nears
                // the end of the projected 400-unit sky-walk leg, seamlessly sending the next 0xB021 leg.
                let next_rem = movement.bypass_change_detection().direction_leg_remaining - step_len;
                if next_rem <= 0.0 {
                    movement.direction_leg_remaining = 240.0;
                } else {
                    movement.bypass_change_detection().direction_leg_remaining = next_rem;
                }
                (GlobalLocation(current_location_2d + movement_vec), None, direction, false)
            },
        };

        if let Some(stroll) = crowd {
            let proposed = next_location.with_y(target_y.unwrap_or(pos.position().0.y));
            if !space.passable(id, &pos, proposed) {
                // Take a short side leg at normal speed. A packed front
                // rank is temporary, so waiting must not clear aggro.
                let aside = space.nearby(id, &pos, proposed, 1, &navmesh, |p| enabled(p) && stroll.in_pursuit_area(p));
                let step = aside.and_then(|end| {
                    let (next, angle, done) = get_next_step(delta, pos.location(), speed, end.to_location());
                    space.passable(id, &pos, next.with_y(end.0.y)).then_some((end, next, angle, done))
                });
                if let Some((end, next, angle, done)) = step {
                    movement.parameter = AgentMovementTarget::Location(end);
                    (next_location, target_y, heading, finished) = (next, Some(end.0.y), angle, done);
                } else {
                    let here = pos.position();
                    pos.move_to(here);
                    transitions.write(StateTransitionEvent {
                        entity, from: AgentState::Moving(movement.parameter), to: AgentState::Idle,
                    });
                    cmd.entity(entity).remove::<Moving>().try_insert(Idle);
                    continue;
                }
            }
        }

        if is_player && movement.is_added() && navmesh.trapped(pos.position()) {
            // An older fault or a saved place. The client cannot leave either, so both start anew.
            let allowed = |place: GlobalLocation| !settings.disabled_regions.contains(&place.to_local().0.id());
            if let Some(free) = navmesh.nearest_way_out(pos.position(), allowed) {
                tracing::warn!(?entity, "a player stood inside a wall and was put next to it");
                pos.move_to(free);
                if let Some(mut goal) = goal {
                    goal.reset();
                }
                transitions.write(StateTransitionEvent {
                    entity,
                    from: AgentState::Moving(movement.parameter),
                    to: AgentState::Idle,
                });
                cmd.entity(entity).remove::<Moving>().try_insert(Idle);
                continue;
            }
        }

        // Check each actual stride against the moving cart, including directional
        // walking and automatic approaches. Mounted transports move with the rider.
        #[cfg(feature = "riding-horses")]
        let tethered = is_player && !rides.on_transport(entity);
        #[cfg(not(feature = "riding-horses"))]
        let tethered = is_player;
        #[cfg(feature = "riding-horses")]
        if is_player && !tethered && companions.as_deref().is_some_and(|pets|pets.town_blocked(entity,&pos,next_location)) {
            // End the link at the last legal road position. Keep both the
            // destination and the goal. Changed<Moving> starts the same leg
            // on the rider's ID and the next tick uses the on-foot speed.
            rides.leave_at_gate(entity);
            movement.set_changed();
            continue;
        }
        let edge = companions.as_deref().filter(|_| tethered)
            .and_then(|pets| pets.tether_limit(entity, &pos, next_location));
        let next_location = edge.unwrap_or(next_location);
        let target_y = if edge.is_some() { None } else { target_y };
        let mut blocked = (is_player && crate::game::arena::forbidden(pos.location(), next_location))
            || settings.disabled_regions.contains(&next_location.to_local().0.id())
            || navmesh.leaves_navmesh(pos.location(), next_location);
        if blocked && is_player {
            pos.interrupt_route();
        }
        if !blocked && pos.location().region().is_dungeon() {
            // Everybody walks on the floor they stand on, up to the next wall.
            match navmesh.walk(pos.position(), next_location, |_| true) {
                Some(height) => pos.step(next_location.with_y(height), heading),
                None => {
                    blocked = true;
                    if is_player {
                        // The client stops at the same wall, but not always in the same place.
                        let here = pos.position();
                        pos.move_to(here);
                    }
                },
            }
        } else if !blocked && monster {
            // Caravans must cross both city gates. Ordinary monsters and
            // hostile raiders retain their town exclusion.
            let floor = if convoy {
                navmesh.raider_walk(pos.position(), next_location, |_| true)
            } else if raider {
                navmesh.raider_walk(pos.position(), next_location, |point| !is_town(point.region()))
            } else {
                navmesh.walkable_height(next_location).filter(|_| !is_town(next_location.region()))
            };
            if let Some(height) = floor {
                pos.step(next_location.with_y(height), heading);
            } else {
                blocked = true;
            }
        } else if !blocked {
            let stride = if is_player { navmesh.player_stride(pos.position(), next_location) } else { Stride::Unknown };
            let floor = match stride {
                Stride::Object(height) => Some(height),
                Stride::Ground => navmesh.ground_height(next_location),
                Stride::Blocked | Stride::Unknown => None,
            };
            if stride == Stride::Blocked {
                blocked = true;
                pos.stop_at_wall();
                if let AgentMovementTarget::Location(target) = movement.parameter {
                    let (here, clicked) = (pos.location(), target.to_location());
                    let lost = if let Some(refusals) = refusals.as_deref_mut() {
                        refusals.add(here, clicked, time.elapsed())
                    } else {
                        let mut refusals = Refusals::new(here);
                        refusals.add(here, clicked, time.elapsed());
                        cmd.entity(entity).try_insert(refusals);
                        false
                    };
                    if lost {
                        tracing::info!(?entity, "A client is told its place {} again, its clicks at {} led nowhere",
                            pos.position().to_local(), target.to_local());
                        pos.stop_lost();
                    }
                }
            } else if let Some(height) = floor {
                pos.step(next_location.with_y(height), heading);
            } else {
                move_with_step(&navmesh, &mut pos, next_location, target_y, heading);
            }
            if let Some(mut refusals) = refusals.filter(|_| !blocked) {
                refusals.walked(pos.location());
            }
        }

        if crowd.is_some() && !blocked {
            space.reserve(id, &pos, pos.position());
        }
        if edge.is_some() && !blocked {
            // The client already predicted the longer leg. Correct the owner too.
            pos.interrupt_route();
            blocked = true;
        }
        if finished || blocked {
            if blocked && is_player {
                // With the place of the click a log shows whether a wall was in between.
                let step = next_location.with_y(pos.position().0.y).to_local();
                match movement.parameter {
                    AgentMovementTarget::Location(target) => debug!(?entity, "A player was stopped at {} before {step} on the way to {}",
                        pos.position().to_local(), target.to_local()),
                    AgentMovementTarget::Direction(way) => debug!(?entity, "A player was stopped at {} before {step} in the direction {}",
                        pos.position().to_local(), way.0),
                }
            }
            transitions.write(StateTransitionEvent {
                entity,
                from: AgentState::Moving(movement.parameter),
                to: AgentState::Idle,
            });
            if blocked {
                if let Some(mut goal) = goal {
                    goal.reset();
                }
            }
            cmd.entity(entity).remove::<Moving>().try_insert(Idle);
        }
    }
}

fn get_next_step(
    time_delta: f32,
    current_location: GlobalLocation,
    speed: f32,
    target: GlobalLocation,
) -> (GlobalLocation, Heading, bool) {
    let direction = target.0 - current_location.0;
    if !direction.is_finite() || direction.is_zero() {
        return (current_location, Heading(0.), true);
    }
    let distance_travelled = speed * time_delta * direction.normalize();
    let angle = Heading::from(direction);
    if direction.magnitude2() < EPSYLON || distance_travelled.magnitude2() >= direction.magnitude2() {
        (target, angle, true)
    } else {
        let new_location = current_location + distance_travelled;
        (new_location, angle, false)
    }
}

fn move_with_step(
    navmesh: &Navmesh,
    pos: &mut Position,
    target: GlobalLocation,
    interpolated_y: Option<f32>,
    heading: Heading,
) {
    let target_location = target.to_local();
    let cur_y = pos.position().0.y;
    let height = match (interpolated_y, navmesh.height_for(target_location)) {
        (Some(y), Some(terrain_y)) => y.max(terrain_y - 40.0),
        (Some(y), None) => y,
        (None, Some(terrain_y)) => {
            // Never snap an elevated player (on a 3D plaza/stairs/bridge mesh) down to the terrain
            // heightmap underneath; only lift if currently below terrain.
            if cur_y < terrain_y - 5.0 {
                terrain_y
            } else {
                cur_y
            }
        },
        (None, None) => cur_y,
    };

    let position = target.with_y(height);
    pos.step(position, heading);
}

pub(crate) fn turning(
    mut query: Query<(&mut Position), With<Idle>>,
    mut reader: MessageReader<PlayerInputEvent<Rotation>>,
) {
    for event in reader.read() {
        let Ok(mut pos) = query.get_mut(event.player) else {
            continue;
        };
        pos.rotate(Heading::from(event.input.heading));
    }
}

#[test]
fn owned_drops_are_reserved_for_the_killer_and_shared_gold_for_the_party() {
    use crate::comp::drop::Drop;
    let [killer, mate, other, back] = [1, 2, 3, 4].map(|index| Entity::from_raw_u32(index).unwrap());
    let shares = Parties::for_test(&[killer, mate], 2);
    let keeps = Parties::for_test(&[killer, mate], 0);
    let id = |unique_id, ref_id| GameEntity { unique_id, ref_id };
    let reference = Box::leak(Box::new(crate::game::loot::fake_gold_item(1)));
    let mut drop = Drop {
        // A damage over time kill knows the killer's UID but not the model.
        owner: Some(EntityReference(killer, id(7, 0))),
        owner_character: Some(70),
        shared_party: None,
        item: Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference,
            variance: None,
            type_data: ItemTypeData::Gold { amount: 1 },
        },
        quest_id: None,
        trader: None,
        claimed: false,
    };
    assert!(may_pick_up(&drop, killer, &id(7, 1907), 70, &keeps));
    assert!(!may_pick_up(&drop, mate, &id(8, 1907), 80, &keeps));
    // Party mates may take the gold only while both are in an item sharing party.
    assert!(may_pick_up(&drop, mate, &id(8, 1907), 80, &shares));
    assert!(!may_pick_up(&drop, other, &id(9, 1907), 90, &shares));
    // After a reconnect the killer has a new entity and UID. The old UID may be reused.
    assert!(may_pick_up(&drop, back, &id(12, 1907), 70, &keeps));
    assert!(!may_pick_up(&drop, other, &id(7, 1907), 90, &keeps));
    // Other owned items stay personal, even in that party.
    drop.item.type_data = ItemTypeData::Consumable { amount: 1 };
    assert!(!may_pick_up(&drop, mate, &id(8, 1907), 80, &shares));
    drop.owner_character = None;
    assert!(may_pick_up(&drop, killer, &id(7, 1907), 70, &keeps));
    drop.owner = None;
    assert!(may_pick_up(&drop, mate, &id(8, 1907), 80, &keeps));
}

#[cfg(test)]
#[path = "skill_damage_tests.rs"]
mod skill_damage_tests;

#[cfg(test)]
#[path = "leveling_tests.rs"]
mod leveling_tests;
