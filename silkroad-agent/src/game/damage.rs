use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::{AgentState, AgentStateQueue, Dead, Idle, PerformingSkill, Transition};
use crate::comp::damage::{DamageReceiver, Invincible};
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{Despawn, GameEntity, Health, Mana};
use crate::event::{DamageReceiveEvent, EntityDeath};
use crate::game::recovery::Recovery;
use crate::game::status::roll_and_apply_debuffs;
use crate::sync::{SynchronizationCollector, Update};
use crate::world::EntityLookup;
use bevy::prelude::*;
use silkroad_game_base::{apply_snow_shield, BadStatusType};
use silkroad_protocol::combat::{
    ActionType, DamageContent, DamageKind, DamageValue, PerEntityDamage, PerformActionError, PerformActionResponse,
    PerformActionUpdate, SkillRelease, SkillPartDamage,
};
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate, SingleBuffRemoved};

use crate::comp::inventory::PlayerInventory;
use silkroad_protocol::inventory::ItemDurabilityUpdate;

// Local server policy. The client receives absolute condition from 3052.
// Count direct hits, never periodic ticks, misses, or each victim of an AoE.
pub(super) const HITS_PER_POINT: u8 = 100;

pub(super) fn wear_hit(inventory: &mut PlayerInventory, attacking: bool) -> Option<ItemDurabilityUpdate> {
    if inventory.busy() { return None; }
    let counter = if attacking { &mut inventory.wear.attacks } else { &mut inventory.wear.hits };
    *counter += 1;
    if *counter < HITS_PER_POINT { return None; }
    *counter = 0;
    let slots: &[u8] = if attacking { &[6] } else { &[0, 1, 2, 3, 4, 5, 7] };
    for offset in 0..slots.len() {
        let idx = (inventory.wear.next_armor + offset) % slots.len();
        let slot = slots[idx];
        let location = inventory.slot_from_raw(slot).ok()?;
        let Some(item) = inventory.get_item_at(location) else { continue };
        if !item.repairable() || item.broken() { continue; }
        let durability = item.durability() - 1;
        if !attacking { inventory.wear.next_armor = (idx + 1) % slots.len(); }
        inventory.set_durability(location, durability);
        return Some(ItemDurabilityUpdate { slot, durability });
    }
    None
}

pub(crate) fn handle_damage(
    mut pets: super::companions::PetDefence,
    mut equipment: Query<(&mut PlayerInventory, &Client)>,
    mut pulses:ResMut<super::pulses::Pulses>,
    time:Res<Time>,
    mut reader: MessageReader<DamageReceiveEvent>,
    mut entities: Query<
        (
            &mut Health,
            Option<&mut Mana>,
            &mut AgentStateQueue,
            &mut DamageReceiver,
            &mut ActiveStatusEffects,
            &GameEntity,
            &Position,
            Option<&mut GoalTracker>,
            Option<&mut Player>,
            Option<&Client>,
            Option<&Invincible>,
            Option<&PerformingSkill>,
            Has<super::instance::Warded>,
        ),
        Without<Recovery>,
    >,
    fighters: super::free_pvp::Fighters,
    nav: Option<Res<crate::ext::Navmesh>>,
    links: super::links::Carriers,
    collector: Res<SynchronizationCollector>,
    mut entity_died: MessageWriter<EntityDeath>,
    mut cmd: Commands,
) {
    let mut splash = Vec::new();
    let mut batch = None;
    for damage_event in reader.read() {
        let key = (damage_event.source.0, damage_event.attack.instance,damage_event.primary.0);
        if batch != Some(key) {
            splash.clear();
            batch = Some(key);
        }
        use crate::event::DamageOrigin;
        let indirect = damage_event.attack.origin != DamageOrigin::Direct;
        let secondary = damage_event.target != damage_event.primary;
        if secondary && !entities.get(damage_event.primary.0).is_ok_and(|(hp,_,_,_,_,id,..)| {
            *id == damage_event.primary.1 && !hp.is_dead()
        }) { continue; }
        // 1. Snapshot attacker metadata & active weapon imbue without aliasing target borrow.
        let (attacker_entity, attacker_is_player, attacker_has_client, attacker_targeting_this, attacker_imbue, attacker_links, temper, longer, source_pos) = {
            let Ok((_, _, _, _, attacker_status, attacker, source_pos, _, attacker_player, attacker_client, _, attacker_skill, _)) =
                entities.get(damage_event.source.0)
            else {
                continue;
            };
            (
                *attacker,
                attacker_player.is_some(),
                attacker_client.is_some(),
                attacker_skill.is_some_and(|s| s.parameter.target.is_entity(damage_event.target.0)),
                attacker_status.active_imbue().cloned(),
                super::links::received(attacker_status)
                    .filter_map(|(partner, effect)| Some((partner, entities.get(partner).ok()?.5.unique_id, effect)))
                    .collect::<Vec<_>>(),
                super::hostility::Temper::of(damage_event, attacker_status),
                super::training::longer(attacker_status, damage_event.attack.skill),
                *source_pos,
            )
        };

        // A calming skill takes hostility from whoever the monster is after.
        let hated = (temper.calm > 0).then(|| {
            let goal = entities.get(damage_event.target.0).ok()?.7?;
            Some(entities.get(goal.attack_target()?).ok()?.5.unique_id)
        }).flatten();
        let magical = damage_event.attack.skill.is_magical_attack();
        let source_distance = match (entities.get(damage_event.source.0), entities.get(damage_event.target.0)) {
            (Ok(source), Ok(target)) => source.6.distance_to(target.6),
            _ => f32::INFINITY,
        };
        let charge = match (entities.get(damage_event.source.0), entities.get(damage_event.target.0), nav.as_deref()) {
            (Ok(source), Ok(target), Some(nav)) if !indirect && !secondary && source.8.is_some() =>
                super::action::charge(damage_event.attack.skill, source.6, target.6, nav)
                    // As with an obstructed charge, keep the hit without moving the attacker.
                    .filter(|end| pets.charge_in_range(damage_event.source.0, source.6, end.to_location())),
            _ => None,
        };
        let mut shares = entities.get(damage_event.target.0).map(|(_, _, _, _, status, ..)| {
            links.of((damage_event.source.0, damage_event.target.0), status, magical, &fighters,
                |member| entities.get(member).ok().map(|(health, ..)| health.current_health))
        }).unwrap_or_default();
        let Ok((
            mut health,
            mut mana,
            mut controller,
            mut receiver,
            mut target_status,
            target,
            target_pos,
            mut target_goal,
            mut target_player,
            _maybe_client,
            invincible,
            _,
            warded,
        )) = entities.get_mut(damage_event.target.0)
        else {
            continue;
        };

        if attacker_entity != damage_event.source.1 || *target != damage_event.target.1 {
            continue;
        }
        let structure = fighters.structure(damage_event.target.0).is_some();
        if structure && (indirect || secondary || !super::disguise::is_plain_blow(damage_event.attack.skill)) {
            continue;
        }
        // Last line of defence for area effects, pulses and summons.
        // The source of a pet's hit is its owner, but a pet never hurts players.
        let pet = matches!(damage_event.attack.origin, DamageOrigin::Companion(_));
        if !fighters.allowed(damage_event.source.0, damage_event.target.0) || (pet && target_player.is_some()) {
            continue;
        }

        let duel = attacker_is_player && target_player.is_some();

        if health.is_dead() {
            if secondary || indirect { continue; }
            if damage_event.attack.prepared {
                collector.send_update(Update::update_all(damage_event.source.0, SkillRelease::Failure {
                    instance: damage_event.attack.instance, error: 0,
                }));
            }
            if attacker_has_client {
                collector.send_update(Update::self_update(
                    damage_event.source.0,
                    PerformActionResponse::Stop(PerformActionError::Completed),
                ));
            }
            if attacker_targeting_this {
                cmd.entity(damage_event.source.0)
                    .try_remove::<PerformingSkill>()
                    .try_insert(Idle);
            }
            continue;
        }

        // Redirect a single monster swing only after the usual combat checks.
        if !attacker_is_player && !indirect && !secondary && splash.is_empty()
            && invincible.is_none() && !damage_event.attack.prepared
            && target_player.as_deref().is_some_and(|owner| pets.retaliate(damage_event, owner))
        {
            continue;
        }

        // 2. Resolve each hit instance (1 for single-hit, 2 for Sword/Blade/Dual Axe/Dagger `mc` attacks, etc.)
        let hp_before = health.current_health;
        let mut total_applied = 0u64;
        let mut landed = 0usize;
        let mut any_non_blocked = false;
        let mut push = false;
        let mut any_knockdown = false;
        let mut hit_parts = Vec::with_capacity(damage_event.hits.len().max(1));

        for hit in &damage_event.hits {
            if health.is_dead() {
                hit_parts.push(SkillPartDamage::Default(DamageValue::new(DamageKind::Standard, 0)));
                continue;
            }
            let raw_amount = if invincible.is_some() || warded || hit.is_blocked {
                0
            } else {
                hit.amount
            };

            let raw_amount = match target_status.wall() {
                Some(wall) if raw_amount > 0 => wall.hold(raw_amount, magical),
                _ => raw_amount,
            };
            let raw_amount = shares.divide(target_status.after_absorption(raw_amount, magical));
            let raw_amount = match target_player.as_deref() {
                Some(owner) if raw_amount > 0 => pets.share(damage_event.target.0, owner, raw_amount, magical),
                _ => raw_amount,
            };
            let amount = if raw_amount > 0 {
                let snow_pct = target_status.snow_shield_pct();
                if snow_pct > 0.0 {
                    if let Some(ref mut target_mana) = mana {
                        let outcome = apply_snow_shield(raw_amount, snow_pct, target_mana.current_mana);
                        if outcome.mp_drained > 0 {
                            target_mana.spend(outcome.mp_drained);
                        }
                        outcome.hp_damage_final
                    } else {
                        raw_amount
                    }
                } else {
                    raw_amount
                }
            } else {
                0
            };

            if !hit.is_blocked {
                any_non_blocked = true;
            }
            if hit.is_knockdown {
                any_knockdown = true;
            }
            if amount > 0 {
                push |= hit.is_knockback;
                landed += 1;
                total_applied = total_applied.saturating_add(u64::from(amount));
                // Receiving damage breaks Sleep immediately (SR_GameServer.exe BadStatus rule)
                target_status.bad_status.on_damage_received();
                health.reduce(amount);
            }

            hit_parts.push(hit_result(hit, amount, health.is_dead(), target_player.is_some()));
        }

        if push && !any_knockdown && !indirect && attacker_is_player && target_player.is_none() && !health.is_dead() {
            use silkroad_data::skilldata::SkillParam;
            let distance = damage_event.attack.skill.params.iter().find_map(|p| match p {
                SkillParam::Knockback { distance, .. } => Some(*distance),
                _ => None,
            });
            if let (Some(nav), Some(distance)) = (nav.as_deref(), distance) {
                if let Some(end) = knockback_end(&source_pos, target_pos, distance, nav) {
                    let start = target_pos.position();
                    let since = time.elapsed();
                    cmd.entity(damage_event.target.0).queue_silenced(move |mut mob: EntityWorldMut| {
                        use crate::agent::state::Moving;
                        if !mob.contains::<Monster>() || mob.get::<Health>().is_none_or(Health::is_dead)
                            || mob.get::<RandomStroll>().is_some_and(|s| !s.in_pursuit_area(end.to_location()))
                        {
                            return;
                        }
                        if mob.get::<Position>().is_none_or(|p| p.position().0 != start.0) { return; }
                        if mob.contains::<crate::agent::component::Agent>() {
                            mob.insert(crate::agent::state::Pushback { start, end, since });
                        } else if let Some(mut position) = mob.get_mut::<Position>() {
                            position.move_to(end);
                        }
                        if mob.contains::<Moving>() {
                            mob.remove::<Moving>().insert(Idle);
                        }
                    });
                }
            }
        }

        if !indirect && !health.is_dead() && total_applied>0 && attacker_has_client {
            pulses.damage(time.elapsed(),damage_event,longer);
        }
        let horror = super::links::received(&target_status).find_map(|(_, effect)| match effect {
            super::links::Effect::Horror { reach, chance, level, duration_ms }
                if !indirect && any_non_blocked && source_distance <= (reach as f32).powi(2) => Some((level, chance, duration_ms, target.unique_id)),
            _ => None,
        });
        // 3. Record total damage + threat (for 1.15x aggro switching and EXP share)
        // A fight between players costs neither side any item condition.
        if !indirect && !duel && landed != 0 && damage_event.source.0 != damage_event.target.0 {
            for (entity, attacking) in [(damage_event.source.0, true), (damage_event.target.0, false)] {
                if attacking && secondary { continue; }
                if let Ok((mut inventory, client)) = equipment.get_mut(entity) {
                    for _ in 0..landed {
                        if let Some(update) = wear_hit(inventory.bypass_change_detection(), attacking) {
                            inventory.set_changed();
                            tracing::debug!(?entity, ?update, "Combat wear");
                            client.send(update);
                        }
                    }
                }
            }
        }
        // Only HP that was actually lost counts. Overkill would inflate the last hitter's EXP share.
        let removed = hp_before.saturating_sub(health.current_health);
        if let Some(hated) = hated {
            receiver.calm(hated, temper.calm);
        }
        if temper.calm > 0 && damage_event.hits.is_empty() {
            // Nothing but calming: this is no attack and draws no hostility.
            continue;
        }
        receiver.record_damage_with_threat(attacker_entity.unique_id, u64::from(removed), temper.threat_pct);
        if target_player.is_none() {
            receiver.provoke(attacker_entity.unique_id, temper.taunt);
        }

        super::toggles::end_broken_wall(damage_event.target.0, &mut target_status, &collector);
        if !indirect && removed > 0 && !health.is_dead() {
            super::toggles::was_hit(damage_event.target.0, &mut target_status, &collector);
        }

        if removed > 0 && target_player.is_none() {
            use super::links::Effect;
            for &(_, guard, effect) in &attacker_links {
                if let Effect::Hostility(percent) = effect {
                    let threat = u64::from(removed) * temper.threat_pct.max(100) / 100;
                    receiver.move_threat(attacker_entity.unique_id, guard, threat * u64::from(percent) / 100);
                }
            }
        }

        // 4. Roll skill & imbue debuffs on living non-blocked targets
        if !indirect && any_non_blocked && !warded && !health.is_dead() && !structure {
            if duel {
                target_status.note_player_source(attacker_entity.unique_id);
            }
            roll_and_apply_debuffs(
                damage_event.attack.skill,
                attacker_imbue.as_ref(),
                attacker_entity.unique_id,
                &mut target_status,
            );
            if any_knockdown {
                target_status
                    .bad_status
                    .apply(BadStatusType::KnockDown, 2_500, 0, 1, attacker_entity.unique_id);
            }
        }

        let part = PerEntityDamage { target: target.unique_id, damage:hit_parts };
        if damage_event.attack.origin == DamageOrigin::Effect {
            // HP sync carries periodic damage without replaying the summon or cast.
        } else if secondary {
            splash.push(part);
        } else {
            let mut parts = vec![part];
            parts.append(&mut splash);
            let damage = DamageContent {
                damage_instances: parts[0].damage.len().clamp(1,u8::MAX as usize) as u8,
                entities:parts,
            };
            let kind = match charge {
                Some(place) => {
                    // The packet moves the attacker for everybody, as with Phantom.
                    cmd.entity(damage_event.source.0).queue_silenced(move |mut attacker: EntityWorldMut| {
                        if let Some(mut position) = attacker.get_mut::<Position>() {
                            position.dash_to(place);
                        }
                    });
                    ActionType::Charge { damage, destination: super::action::skill_point(place) }
                },
                None => ActionType::Attack { damage },
            };
            let instance = damage_event.attack.instance;
            if damage_event.attack.prepared {
                tracing::info!(
                    instance,
                    damage = total_applied,
                    lethal = health.is_dead(),
                    "B071 bow release"
                );
                collector.send_update(Update::update_all(
                    damage_event.source.0,
                    SkillRelease::Success {
                        instance,
                        target: target.unique_id,
                        kind,
                    },
                ));
            } else {
                // Only the displayed attacker changes. Threat, loot and XP stay with the owner.
                let attacker = match damage_event.attack.origin {
                    DamageOrigin::Companion(uid) => uid,
                    _ => attacker_entity.unique_id,
                };
                let packet = PerformActionUpdate::success(
                    damage_event.attack.skill.ref_id,
                    attacker,
                    target.unique_id,
                    instance,
                    kind,
                );
                collector.send_update(Update::update_all(damage_event.source.0, packet));
            }
    
        }

        if health.is_dead() {
            if let Some(goal) = target_goal.as_deref_mut() {
                goal.reset();
            }
            if let Some(player) = target_player.as_deref_mut() {
                player.reverse.death(*target_pos);
            }
            let (had_bad, removed_tokens) = target_status.clear_all();
            for token in removed_tokens {
                collector.send_update(Update::update_all(
                    damage_event.target.0,
                    SingleBuffRemoved { count: 1, token },
                ));
            }
            if had_bad || target_status.last_sent_bad_status_mask != 0 {
                target_status.last_sent_bad_status_mask = 0;
                collector.send_update(Update::update_all(
                    damage_event.target.0,
                    EntityBarsUpdate {
                        unique_id: target.unique_id,
                        source: EntityBarUpdateSource::Damage,
                        updates: EntityBarUpdates::Status {
                            effects: 0,
                            levels: Vec::new(),
                        },
                    },
                ));
            }
            // Queue Stop(Completed) into SynchronizationCollector strictly AFTER 0xB070 KillingBlow
            // so the client processes the killing blow first and then cleanly resets its attack state.
            if !indirect && !secondary && attacker_has_client && !damage_event.attack.prepared {
                collector.send_update(Update::self_update(
                    damage_event.source.0,
                    PerformActionResponse::Stop(PerformActionError::Completed),
                ));
            }
            if !indirect && attacker_targeting_this && !damage_event.attack.prepared {
                cmd.entity(damage_event.source.0)
                    .try_remove::<PerformingSkill>()
                    .try_insert(Idle);
            }
            // Nobody gains anything from a wall. The war sees by itself that it fell.
            if !structure {
                entity_died.write(EntityDeath {
                    died: damage_event.target,
                    killer: Some(damage_event.source),
                });
            }
            controller.clear();
            controller.push(Transition::force(AgentState::Dead));
        }
        // The mask of horror stuns whoever strikes its bearer from close by.
        if let Some((level, chance, duration, bearer)) = horror {
            if let Ok((_, _, _, _, mut status, _, _, _, player, ..)) = entities.get_mut(damage_event.source.0) {
                let chance = status.resisted_chance(BadStatusType::Stun, level, chance);
                let duration = status.equipment.duration(BadStatusType::Stun, duration);
                if rand::random_range(0u8..100) < chance {
                    if player.is_some() {
                        status.note_player_source(bearer);
                    }
                    status.bad_status.apply(BadStatusType::Stun, duration, 0, level, bearer);
                }
            }
        }
        // The health bars tell the clients. Nobody hit the carriers.
        for (carrier, _, taken) in shares.carriers.into_iter().filter(|(_, _, taken)| *taken > 0) {
            if let Ok((mut health, .., false)) = entities.get_mut(carrier) {
                let taken = taken.min(health.current_health.saturating_sub(1));
                health.reduce(taken);
            }
        }
        for &(bard, _, effect) in attacker_links.iter().filter(|_| !indirect && removed > 0) {
            if let super::links::Effect::Mana { percent, most } = effect {
                if let Ok((health, Some(mut mana), ..)) = entities.get_mut(bard) {
                    let gain = (u64::from(removed) * u64::from(percent) / 100).min(most.into()) as u32;
                    if gain > 0 && !health.is_dead() {
                        mana.regenerate(gain);
                    }
                }
            }
        }
        if !indirect && !secondary && attacker_is_player {
            if let Ok((_, _, _, _, mut status, ..)) = entities.get_mut(damage_event.source.0) {
                super::toggles::attacked_somebody(damage_event.source.0, &mut status, &collector);
                status.ambush = false;
            }
        }
        // Bard damage transfer only credits actual HP loss, excluding overkill and shields.
        if removed > 0 && damage_event.attack.skill.directed_damage().is_some() {
            let params=&damage_event.attack.skill.params;
            use silkroad_data::skilldata::SkillParam;
            if params.iter().any(|p|matches!(p,SkillParam::Extension{tag,..} if tag=="lfst")) {
                if let Some(pct)=params.iter().find_map(|p|match p {
                    SkillParam::Extension{tag,values} if tag=="mwhs"=>values.first(),_=>None
                }) {
                    if let Ok((mut hp,..))=entities.get_mut(damage_event.source.0) {
                        if !hp.is_dead(){hp.regenerate(super::revival::Restore::points(0,(*pct).min(100) as u8,removed));}
                    }
                }
            }
            for param in params {
                if let silkroad_data::skilldata::SkillParam::DamageTransfer { hp: 0, mp } = *param {
                    if let Ok((_, Some(mut mana), ..)) = entities.get_mut(damage_event.source.0) {
                        mana.regenerate((u64::from(removed) * u64::from(mp.min(100)) / 100) as u32);
                    }
                    break;
                }
            }
        }
    }
}

pub(crate) fn attack_player(
    mut query: Query<
        (
            &Health,
            &DamageReceiver,
            &mut GoalTracker,
            &mut AgentStateQueue,
            &RandomStroll,
            &Position,
            Option<&ActiveStatusEffects>,
        ),
        (With<Monster>, Without<Dead>),
    >,
    players: Query<(&GameEntity, &Position), (With<Player>, Without<Dead>, Without<Recovery>, Without<super::stealth::Hidden>)>,
    lookup: Res<EntityLookup>,
    mut events: MessageReader<DamageReceiveEvent>,
) {
    for event in events.read() {
        let Ok((health, receiver, mut goal, mut state, stroll, place, status)) = query.get_mut(event.target.0) else {
            continue;
        };
        if health.is_dead() || stroll.returning || status.is_some_and(|status| status.bad_status.has(BadStatusType::Confusion)) {
            continue;
        }

        // Resolve current target's unique_id (if any) for 1.15x threat hysteresis (0x0066C790)
        let current_target_entity = goal.attack_target();
        let current_target_uid = current_target_entity
            .and_then(|ent| players.get(ent).ok())
            .map(|(ge, _)| ge.unique_id);

        let calm = event.hits.is_empty() && super::hostility::calms(event.attack.skill);
        let preferred_entity = receiver
            .highest_threat_attacker(current_target_uid)
            .and_then(|uid| lookup.get_entity_for_id(uid))
            .filter(|&ent| {
                players
                    .get(ent)
                    .is_ok_and(|(_, pos)| pos.copy_number() == place.copy_number() && stroll.in_pursuit_area(pos.location()))
            })
            .or_else(|| {
                if calm {
                    return None;
                }
                players
                    .get(event.source.0)
                    .ok()
                    .filter(|(_, pos)| pos.copy_number() == place.copy_number() && stroll.in_pursuit_area(pos.location()))
                    .map(|_| event.source.0)
            });

        let Some(chosen) = preferred_entity else {
            // Nobody is hated any more. The monster lets go and walks home.
            if calm && current_target_entity.is_some() {
                goal.reset();
                state.push(Transition::force(AgentState::Idle));
            }
            continue;
        };

        if current_target_entity != Some(chosen) {
            goal.switch_goal(AgentGoal::attacking(chosen));
            state.push(Transition::force(AgentState::Idle));
        }
    }
}

pub(crate) fn handle_monster_death(query: Query<Entity, (Added<Dead>, With<Monster>)>, mut cmd: Commands) {
    for entity in query.iter() {
        cmd.entity(entity).try_insert(Despawn::despawn_after_seconds(5));
    }
}

/// Finish with one B023 correction and restore the current (possibly slowed) speeds.
pub(super) fn advance_pushbacks(
    time: Res<Time>,
    mut targets: Query<(Entity, &GameEntity, &Health, &mut Position, &crate::agent::state::Pushback, &crate::agent::component::Agent)>,
    collector: Res<SynchronizationCollector>,
    mut cmd: Commands,
) {
    use crate::agent::state::Pushback;
    for (entity, id, hp, mut pos, push, agent) in &mut targets {
        let delta = push.end.0 - push.start.0;
        let elapsed = time.elapsed().saturating_sub(push.since).as_secs_f32();
        let fraction = elapsed * Pushback::SPEED / delta.x.hypot(delta.z);
        if !hp.is_dead() && !pos.needs_correction() && !pos.dashed() {
            if fraction < 1. {
                let heading = pos.rotation();
                pos.step(silkroad_game_base::GlobalPosition(push.start.0 + delta * fraction), heading);
                continue;
            }
            pos.move_to(push.end);
        }
        cmd.entity(entity).try_remove::<Pushback>();
        collector.send_update(Update::update_all(entity, silkroad_protocol::movement::ChangeSpeed {
            entity: id.unique_id, walk_speed: agent.walking_speed, running_speed: agent.running_speed,
        }));
    }
}

// Skill distance and field coordinates are both in decimetres. Normalize
// horizontally so neither range nor elevation multiplies the push.
fn knockback_end(from: &Position, to: &Position, distance: u16, nav: &crate::ext::Navmesh)
    -> Option<silkroad_game_base::GlobalPosition> {
    let delta = to.location().0 - from.location().0;
    let length = delta.x.hypot(delta.y);
    if distance == 0 || !length.is_finite() || length < 0.001 || from.copy_number() != to.copy_number() {
        return None;
    }
    let end = to.location() + delta * (f32::from(distance) / length);
    super::action::dash(to, end, nav)
}

fn hit_result(hit: &crate::event::DamageHitInstance, amount: u32, dead: bool, player: bool) -> SkillPartDamage {
    let kind = if hit.is_crit { DamageKind::Critical } else { DamageKind::Standard };
    let value = DamageValue::new(kind, amount);
    if hit.is_blocked {
        SkillPartDamage::Block
    } else if dead {
        SkillPartDamage::KillingBlow(value)
    } else if hit.is_knockdown {
        SkillPartDamage::KnockDown(value)
    } else if hit.is_knockback && player {
        SkillPartDamage::Knockback(value)
    } else {
        // Monster displacement is sent once through the normal B023 correction.
        SkillPartDamage::Default(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::goal::{AgentGoal, GoalTracker};
    use crate::comp::EntityReference;
    use crate::event::{DamageHitInstance, SkillDefinition};
    use crate::game::status::tests::dummy_skill;
    use silkroad_data::skilldata::SkillType;
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    use silkroad_game_base::{GlobalPosition, Heading};

    fn spawn(app: &mut App, uid: u32, hp: u32) -> EntityReference {
        let id = GameEntity { unique_id: uid, ref_id: uid };
        let position = Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)), Heading(0.));
        let entity = app
            .world_mut()
            .spawn((id, position, Health::new(hp), AgentStateQueue::default(), DamageReceiver::default(),
                ActiveStatusEffects::default(), GoalTracker::default()))
            .id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        EntityReference(entity, id)
    }

    fn player(app: &mut App, uid: u32) -> EntityReference {
        let reference = spawn(app, uid, 100);
        app.world_mut().entity_mut(reference.0).insert(Player::for_test("player"));
        reference
    }

    fn mob(app: &mut App, uid: u32, hp: u32) -> EntityReference {
        let reference = spawn(app, uid, hp);
        let mut stroll = RandomStroll::new(
            silkroad_game_base::GlobalLocation(cgmath::Vector2::new(10_000., 10_000.)), 500., 1..2);
        stroll.leash = 500.;
        app.world_mut().entity_mut(reference.0).insert((
            Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) },
            stroll,
        ));
        reference
    }

    fn hit(app: &mut App, source: EntityReference, target: EntityReference, amounts: &[u32]) {
        let skill = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![])));
        app.world_mut().write_message(DamageReceiveEvent {
            primary: target,
            source,
            target,
            attack: SkillDefinition { origin: crate::event::DamageOrigin::Direct, skill, instance: source.1.unique_id, prepared: false },
            hits: amounts
                .iter()
                .map(|&amount| DamageHitInstance {
                    amount,
                    is_crit: false,
                    is_blocked: false,
                    is_knockdown: false,
                    is_knockback: false,
                })
                .collect(),
            threat_pct: 100,
        });
    }

    fn arena() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityLookup>()
            .init_resource::<SynchronizationCollector>()
            .init_resource::<crate::game::pulses::Pulses>()
            .add_message::<DamageReceiveEvent>()
            .add_message::<EntityDeath>()
            .add_systems(Update, (handle_damage, attack_player).chain());
        app
    }

    fn hp(app: &App, target: EntityReference) -> u32 {
        app.world().get::<Health>(target.0).unwrap().current_health
    }

    #[test]
    fn knockback_respects_distance_and_walls() {
        use crate::ext::Navmesh;
        let at = |x, z| Position::new(GlobalPosition(cgmath::Vector3::new(x, 0., z)), Heading(0.));
        let target = at(10000., 10000.);
        let region = target.position().region();
        let nav = Navmesh::flat_for_test(region);
        for scale in [1., 50.] {
            let from = at(10000. - 3. * scale, 10000. - 4. * scale);
            let end = knockback_end(&from, &target, 50, &nav).unwrap();
            assert_eq!(end.0, cgmath::Vector3::new(10030., 0., 10040.));
        }
        assert!(knockback_end(&target, &target, 50, &nav).is_none());
        let wall = Navmesh::walled_for_test(region, Some(target.as_protocol().pos_x + 20.));
        assert!(knockback_end(&at(9990., 10000.), &target, 50, &wall).is_none());
    }

    #[test]
    fn knockback_moves_once_and_reports_the_same_place_to_both_viewers() {
        let skill = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![
            silkroad_data::skilldata::SkillParam::Knockback { chance: 100, distance: 50 },
        ])));
        check_push(skill, false);
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 from 1.696"]
    fn power_shot_and_upgrades_push_only_on_the_configured_stages() {
        use silkroad_data::skilldata::SkillParam;
        let skills = crate::world::packed_test_skills();
        let mut stages = 0;
        for skill in skills.iter().filter(|s| s.id.starts_with("SKILL_EU_ROG_BOWA_POWER_")) {
            assert!(!skill.params.iter().any(|p| matches!(p, SkillParam::Knockdown { .. })));
            let expected = if skill.id.contains("_POWER_B2_") { 75 } else { 50 };
            if skill.params.iter().any(|p| matches!(p, SkillParam::Knockback { chance, distance: 50 } if *chance == expected)) {
                stages += 1;
            } else {
                assert!(skill.next_in_chain.is_some(), "{}", skill.id);
            }
        }
        assert_eq!(stages, 38);
        for id in [8073, 8101, 35946, 35956] {
            check_push(skills.find_id(id).unwrap(), id == 8073);
        }
        let blast = skills.find_id(8170).unwrap();
        assert!(blast.params.iter().any(|p| matches!(p, SkillParam::Knockdown { chance: 50, .. })));
    }

    fn check_push(skill: &'static silkroad_data::skilldata::RefSkillData, prepared: bool) {
        use crate::comp::visibility::Visibility;
        use crate::agent::state::StateTransitionEvent;
        use crate::agent::component::Agent;
        use crate::agent::state::Pushback;
        use silkroad_protocol::movement::{ChangeSpeed, EntityMovementInterrupt, PlayerMovementResponse};
        use std::time::Duration;
        use skrillax_server::Connection;
        let mut app = arena();
        app.add_message::<StateTransitionEvent>();
        #[cfg(feature = "riding-horses")]
        app.init_resource::<crate::game::mounts::Rides>();
        crate::sync::install_movement_sync(&mut app);
        let target = mob(&mut app, 3, 100);
        let start = *app.world().get::<Position>(target.0).unwrap();
        app.insert_resource(crate::ext::Navmesh::flat_for_test(start.position().region()));
        let mut view = Visibility::with_radius(500.);
        let [(source, first), (_, second)] = [1, 2].map(|uid| {
            let viewer = player(&mut app, uid);
            let (connection, peer) = Connection::detached();
            let mut seen = Visibility::with_radius(500.);
            seen.entities_in_radius.insert(target);
            view.entities_in_radius.insert(viewer);
            app.world_mut().get_mut::<Player>(viewer.0).unwrap().character.state = silkroad_game_base::SpawningState::Finished;
            app.world_mut().entity_mut(viewer.0).insert((Client(connection), seen,
                Position::new(GlobalPosition(cgmath::Vector3::new(9980., 0., 10000.)), Heading(0.))));
            (viewer, peer)
        });
        app.world_mut().entity_mut(target.0).insert((view, Agent::default()));
        app.add_systems(Update, advance_pushbacks.before(handle_damage));
        app.world_mut().write_message(DamageReceiveEvent {
            primary: target, source, target,
            attack: SkillDefinition { origin: crate::event::DamageOrigin::Direct, skill, instance: 1, prepared },
            hits: vec![DamageHitInstance {
                amount: 10, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: true,
            }; 2],
            threat_pct: 100,
        });
        app.update();
        let destination = app.world().get::<Pushback>(target.0).unwrap().end;
        assert_eq!(app.world().get::<Position>(target.0).unwrap().position().0.x, 10000.);
        for peer in [&first, &second] {
            let mut speeds = 0;
            let mut starts = 0;
            while let Some(packet) = peer.sent() {
                assert!(packet.as_packet::<EntityMovementInterrupt>().is_none());
                if let Some(speed) = packet.as_packet::<ChangeSpeed>() {
                    assert_eq!((speed.entity, speed.running_speed, speed.walk_speed), (3, Pushback::SPEED, Pushback::SPEED));
                    speeds += 1;
                }
                if let Some(motion) = packet.as_packet::<PlayerMovementResponse>() {
                    assert_eq!((speeds, motion.player_id), (1, 3));
                    assert_eq!(motion.source_position.unwrap().x, crate::comp::pos::source(start.position().to_local()).x);
                    let xyz = |dest| match dest {
                        silkroad_protocol::movement::MovementDestination::Location { region, x, y, z } => (region, x, y, z),
                        _ => panic!("push must have a destination"),
                    };
                    assert_eq!(xyz(motion.destination), xyz(crate::comp::pos::destination(destination.to_local())));
                    starts += 1;
                }
            }
            assert_eq!(starts, 1);
        }
        for x in [10025., 10050.] {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(125));
            app.update();
            assert_eq!(app.world().get::<Position>(target.0).unwrap().position().0.x, x);
        }
        assert!(app.world().get::<Pushback>(target.0).is_none());
        assert!(!app.world().get::<ActiveStatusEffects>(target.0).unwrap().bad_status.has(BadStatusType::KnockDown));
        let end = app.world().get::<Position>(target.0).unwrap();
        assert_eq!(end.position().0.x, 10050.);
        let expected = end.as_protocol();
        app.update();
        for peer in [first, second] {
            let mut count = 0;
            let mut restored = 0;
            while let Some(packet) = peer.sent() {
                assert!(packet.as_packet::<PlayerMovementResponse>().is_none());
                if let Some(speed) = packet.as_packet::<ChangeSpeed>() {
                    assert_eq!((speed.entity, speed.running_speed, speed.walk_speed), (3, 50., 16.));
                    restored += 1;
                }
                if let Some(update) = packet.as_packet::<EntityMovementInterrupt>() {
                    assert_eq!(update.entity_id, 3);
                    assert_eq!(update.position.region, expected.region);
                    assert_eq!(update.position.pos_x, expected.pos_x);
                    assert_eq!(update.position.pos_y, expected.pos_y);
                    assert_eq!(update.position.pos_z, expected.pos_z);
                    count += 1;
                }
            }
            assert_eq!((count, restored), (1, 1));
        }
    }

    #[test]
    fn stationary_mob_hit_keeps_damage_without_displacement() {
        let mut hit = DamageHitInstance {
            amount: 73, is_crit: true, is_blocked: false, is_knockdown: false, is_knockback: true,
        };
        assert!(matches!(hit_result(&hit, 60, false, false),
            SkillPartDamage::Default(DamageValue { amount: 60, kind: DamageKind::Critical, .. })));
        assert!(matches!(hit_result(&hit, 60, false, true), SkillPartDamage::Knockback(_)));
        assert!(matches!(hit_result(&hit, 60, true, false), SkillPartDamage::KillingBlow(_)));
        hit.is_knockdown = true;
        assert!(matches!(hit_result(&hit, 60, false, false), SkillPartDamage::KnockDown(_)));
        hit.is_blocked = true;
        assert!(matches!(hit_result(&hit, 0, false, false), SkillPartDamage::Block));
    }

    #[test]
    fn players_cannot_damage_players_while_monsters_still_can() {
        let mut app = arena();
        let [a, b] = [1, 2].map(|uid| player(&mut app, uid));
        let m = mob(&mut app, 3, 100);
        hit(&mut app, a, b, &[40]);
        app.update();
        assert_eq!(hp(&app, b), 100);
        assert_eq!(app.world().get::<DamageReceiver>(b.0).unwrap().all_attackers().count(), 0);
        hit(&mut app, m, b, &[40]);
        hit(&mut app, a, m, &[40]);
        app.update();
        assert_eq!((hp(&app, b), hp(&app, m)), (60, 60));
    }

    #[test]
    fn a_warded_ghost_takes_nothing_until_the_ward_falls() {
        let mut app = arena();
        let a = player(&mut app, 1);
        let ghost = mob(&mut app, 3, 100);
        app.world_mut().entity_mut(ghost.0).insert(crate::game::instance::Warded);
        hit(&mut app, a, ghost, &[40]);
        app.update();
        assert_eq!(hp(&app, ghost), 100);
        app.world_mut().entity_mut(ghost.0).remove::<crate::game::instance::Warded>();
        hit(&mut app, a, ghost, &[40]);
        app.update();
        assert_eq!(hp(&app, ghost), 60);
    }

    #[test]
    fn a_warded_ghost_catches_no_states() {
        use crate::event::DamageOrigin;
        use silkroad_data::skilldata::SkillParam;
        for warded in [true, false] {
            let mut app = arena();
            let a = player(&mut app, 1);
            let ghost = mob(&mut app, 3, 100);
            if warded {
                app.world_mut().entity_mut(ghost.0).insert(crate::game::instance::Warded);
            }
            let stun = SkillParam::Stun { duration: 5_000, chance: 100, level: 3 };
            let skill = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![stun])));
            let blow = DamageHitInstance {
                amount: 40, is_crit: false, is_blocked: false, is_knockdown: true, is_knockback: false,
            };
            app.world_mut().write_message(DamageReceiveEvent {
                primary: ghost, source: a, target: ghost,
                attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance: 5, prepared: false },
                hits: vec![blow],
                threat_pct: 100,
            });
            app.update();
            let status = &app.world().get::<ActiveStatusEffects>(ghost.0).unwrap().bad_status;
            assert_eq!(status.is_empty(), warded, "{:?}", status.active().collect::<Vec<_>>());
        }
    }

    #[test]
    fn overkill_does_not_inflate_the_share_of_the_last_hitter() {
        let mut app = arena();
        let [a, b] = [1, 2].map(|uid| player(&mut app, uid));
        let m = mob(&mut app, 3, 100);
        hit(&mut app, a, m, &[90]);
        hit(&mut app, b, m, &[5_000, 5_000]);
        hit(&mut app, a, m, &[5_000]);
        app.update();
        let receiver = app.world().get::<DamageReceiver>(m.0).unwrap();
        assert_eq!((receiver.total_damage_of(1), receiver.total_damage_of(2)), (90, 10));
        assert_eq!(app.world_mut().resource_mut::<Messages<EntityDeath>>().drain().count(), 1);
    }

    #[test]
    fn a_pure_debuff_draws_aggro_without_damage_or_experience() {
        let mut app = arena();
        let caster = player(&mut app, 1);
        let m = mob(&mut app, 3, 100);
        let skill = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![])));
        app.world_mut().write_message(crate::game::action::debuff_threat(caster, m, skill, 9));
        app.update();
        assert_eq!(hp(&app, m), 100);
        assert_eq!(app.world().get::<GoalTracker>(m.0).unwrap().attack_target(), Some(caster.0));
        assert_eq!(app.world().get::<DamageReceiver>(m.0).unwrap().total_damage(), 0);
        // An aggro switch leaves an engaged monster on the stronger attacker.
        app.world_mut().get_mut::<GoalTracker>(m.0).unwrap().switch_goal(AgentGoal::none());
        let other = player(&mut app, 2);
        hit(&mut app, other, m, &[50]);
        app.world_mut().write_message(crate::game::action::debuff_threat(caster, m, skill, 10));
        app.update();
        assert_eq!(app.world().get::<GoalTracker>(m.0).unwrap().attack_target(), Some(other.0));
    }
}
