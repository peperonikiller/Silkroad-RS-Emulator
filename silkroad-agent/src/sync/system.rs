use crate::agent::component::MovementState;
use crate::agent::state::{AgentState, Dead, Idle, MovementTarget, Moving, PickingUp, StateTransitionEvent};
use crate::comp::damage::Invincible;
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::player::{Player, StatPoints};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::{Invisible, Visibility};
use crate::comp::{EntityReference, GameEntity, Health, Mana};
use crate::game::combat_stats::build_character_stats_message;
use crate::game::exp::LevelUpEvent;
use crate::game::recovery::Recovery;
use crate::game::stealth::{self, Sight};
use crate::sync::{SelfUpdate, SynchronizationCollector, Update};
use bevy::prelude::*;
use silkroad_game_base::{Heading, LocalPosition, MovementSpeed};
use silkroad_protocol::character::CharacterStatsMessage;
use silkroad_protocol::combat::ReceiveExperience;
use silkroad_protocol::movement::{
    EntityMovementInterrupt, MovementDestination, PlayerMovementResponse,
};
use silkroad_protocol::skill::LevelUpMasteryResponse;
use silkroad_protocol::world::{
    buff_names_scorner, AliveState, BodyState, BuffAdded, CharacterPointsUpdate, EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate,
    EntityUpdateState, LevelUpEffect, MovementTypeUpdate, PlayerPickupAnimation, UpdatedState,
};
use std::ops::Deref;

/// This client already got the buff in this frame, in a spawn message or in the
/// list after loading. The official client makes a new icon for each B0BD, even
/// for a token that it knows. The first icon then never ends, and the client
/// damages its memory once its character disappears (00DCDA90, 010535D0, 01053910).
fn announced(view: &Visibility, buff: &BuffAdded) -> bool {
    view.announced_buffs.contains(&buff.token)
}

/// Scorn whose victim does not see the rogue yet, who may just come out of hiding.
/// The official client looks for the rogue at once and closes if it knows nobody
/// with that number (00DCDCA9).
pub(crate) type UnseenScorn = Vec<(Entity, BuffAdded)>;

pub(crate) fn synchronize_updates(
    mut update_collector: ResMut<SynchronizationCollector>,
    mut unseen_scorn: Local<UnseenScorn>,
    mut missed_motion: Local<std::collections::HashSet<(Entity, EntityReference)>>,
    monsters: Query<(&Position, &crate::agent::component::Agent, &MovementState, Option<&Moving>),
        (With<crate::comp::monster::Monster>, Without<Dead>, Without<Recovery>)>,
    source_query: Query<(Option<&Client>, &Visibility, &GameEntity), Without<Recovery>>,
    others: Query<(&Client, &Player, &Visibility), Without<Recovery>>,
    sight: Sight,
) {
    let concealed = sight.concealed();
    let sees_scorner = |victim: Entity, view: &Visibility, buff: &BuffAdded| view.entities_in_radius.iter()
        .any(|seen| seen.1.unique_id == buff.scorned_by && !view.unannounced.contains(seen) && sight.can_see(victim, seen.0));
    for update in update_collector.collect_updates() {
        if let Ok((client, visibility, identity)) = source_query.get(update.source) {
            if let Some(client) = client {
                if let Some(self_packet) = update.change_self {
                    // `load_finished` lists the own buffs, in this frame or later.
                    let listed = matches!(&self_packet, SelfUpdate::BuffAdded(buff)
                        if others.get(update.source).is_ok_and(|(_, player, view)| {
                            player.character.state != silkroad_game_base::SpawningState::Finished || announced(view, buff)
                        }));
                    match self_packet {
                        _ if listed => {},
                        SelfUpdate::BuffAdded(buff) if buff_names_scorner(buff.skill_id) && !sees_scorner(update.source, visibility, &buff) => {
                            unseen_scorn.push((update.source, buff));
                        },
                        SelfUpdate::SingleBuffRemoved(gone) if unseen_scorn.iter().any(|(_, buff)| buff.token == gone.token) => {
                            unseen_scorn.retain(|(_, buff)| buff.token != gone.token);
                        },
                        packet => client.send(packet),
                    }
                }
            }

            if let Some(other_packet) = update.change_others {
                // Both 30BF and B021 touch UI objects before the official client
                // has built them. Hold nearby motion until FinishLoading. 3207
                // reaches the same functions (009DF680). `disguise::catch_up`
                // sends a look that was held back.
                use crate::sync::OtherUpdate;
                let motion = matches!(&other_packet,
                    OtherUpdate::EntityUpdateState(EntityUpdateState { update: UpdatedState::Movement(_), .. })
                    | OtherUpdate::PlayerMovementResponse(_) | OtherUpdate::EntityMovementInterrupt(_) | OtherUpdate::ChangeSpeed(_)
                    | OtherUpdate::LookChanged(_)
                );
                let source = EntityReference(update.source, *identity);
                for (viewer, client, player, view) in visibility
                    .entities_in_radius
                    .iter()
                    .filter_map(|reference| others.get(reference.0).ok().map(|(client, player, view)| (reference.0, client, player, view)))
                {
                    // The source sees this player, but may be hidden or just
                    // taken away from their client. 3038 and 3039 for an unknown
                    // character stop the official client (00A0C8AC).
                    if !view.entities_in_radius.contains(&source) || view.unannounced.contains(&source)
                        || !sight.can_see(viewer, update.source) {
                        continue;
                    }
                    if motion && player.character.state != silkroad_game_base::SpawningState::Finished {
                        // Never play motion during loading. Keep only the identity
                        // so an old target or an earlier speed cannot be replayed.
                        if monsters.contains(update.source) {
                            missed_motion.insert((viewer, source));
                        }
                        continue;
                    }
                    if matches!(&other_packet, OtherUpdate::BuffAdded(buff) if announced(view, buff)) {
                        continue;
                    }
                    let Some(packet) = stealth::without_unseen(&other_packet, &concealed, view, |target| sight.can_see(viewer, target)) else {
                        continue;
                    };
                    client.send(packet);
                }
            }
        }
    }
    missed_motion.retain(|&(viewer, source)| {
        let Ok((client, player, view)) = others.get(viewer) else { return false };
        if !view.entities_in_radius.contains(&source) || view.unannounced.contains(&source)
            || !sight.can_see(viewer, source.0) {
            return false;
        }
        let Ok((pos, agent, pace, moving)) = monsters.get(source.0) else { return false };
        if player.character.state != silkroad_game_base::SpawningState::Finished {
            return true;
        }
        let actor = source.1;
        client.send(silkroad_protocol::movement::ChangeSpeed {
            entity: actor.unique_id, walk_speed: agent.walking_speed, running_speed: agent.running_speed,
        });
        let mode = match **pace {
            MovementSpeed::Walking => MovementTypeUpdate::Walking,
            _ => MovementTypeUpdate::Running,
        };
        client.send(EntityUpdateState { unique_id: actor.unique_id, update: UpdatedState::Movement(mode) });
        if let Some(MovementTarget::Location(end)) = moving.map(|m| m.parameter) {
            client.send(create_movement_packet(&actor,
                MovementUpdate::StartMove(pos.position().to_local(), end.to_local())));
        } else {
            client.send(EntityMovementInterrupt { entity_id: actor.unique_id, position: pos.as_protocol() });
        }
        false
    });
    unseen_scorn.retain(|&(victim, buff)| {
        let Ok((Some(client), view, _)) = source_query.get(victim) else { return false };
        let seen = sees_scorner(victim, view, &buff);
        if seen {
            client.send(buff);
        }
        !seen
    });
}

pub(crate) fn system_collect_bars_update(
    collector: Res<SynchronizationCollector>,
    mut query: Query<(Entity, &GameEntity, &Health, &Mana), Or<(Changed<Health>, Changed<Mana>)>>,
    monsters: Query<(Entity, &GameEntity, &Health), (Changed<Health>, With<Monster>, Without<Mana>)>,
) {
    // A monster has no mana. Its losses are told with the hit, only what it regains is new.
    for (entity, monster, health) in &monsters {
        if health.collect_change().is_some_and(|change| change > 0) && !health.is_dead() {
            let update = EntityBarsUpdate::hp(monster.unique_id, EntityBarUpdateSource::Regen, health.current_health);
            collector.send_update(Update::others_update(entity, update));
        }
    }
    for (entity, game_entity, health, mana) in query.iter_mut() {
        match (health.collect_change(), mana.collect_change()) {
            (Some(change_hp), Some(change_mp)) if change_hp > 0 && change_mp > 0 => {
                let update = EntityBarsUpdate {
                    unique_id: game_entity.unique_id,
                    source: EntityBarUpdateSource::Regen,
                    updates: EntityBarUpdates::Both {
                        hp: health.current_health,
                        mp: mana.current_mana,
                    },
                };

                collector.send_update(Update {
                    source: entity,
                    change_self: Some(update.clone().into()),
                    change_others: Some(update.into()),
                })
            },
            (None, None) => continue,
            (change_hp, change_mp) => {
                if let Some(change) = change_hp {
                    let update = EntityBarsUpdate {
                        unique_id: game_entity.unique_id,
                        source: if change < 0 {
                            EntityBarUpdateSource::Damage
                        } else {
                            EntityBarUpdateSource::Regen
                        },
                        updates: EntityBarUpdates::HP {
                            amount: health.current_health,
                        },
                    };

                    collector.send_update(Update::update_all(entity, update));
                }

                if let Some(change) = change_mp {
                    let update = EntityBarsUpdate {
                        unique_id: game_entity.unique_id,
                        source: if change < 0 {
                            EntityBarUpdateSource::Damage
                        } else {
                            EntityBarUpdateSource::Regen
                        },
                        updates: EntityBarUpdates::MP {
                            amount: mana.current_mana,
                        },
                    };

                    collector.send_update(Update::update_all(entity, update));
                }
            },
        }
    }
}

pub(crate) fn system_collect_sp_update(
    collector: Res<SynchronizationCollector>,
    query: Query<(Entity, Ref<SP>), Changed<SP>>,
) {
    for (entity, sp) in query.iter() {
        if sp.is_added() {
            continue;
        }

        let sp = sp.into_inner();
        collector.send_update(Update {
            source: entity,
            change_self: Some(CharacterPointsUpdate::sp(sp.current()).into()),
            change_others: None,
        })
    }
}

pub(crate) fn system_collect_exp_update(
    collector: Res<SynchronizationCollector>,
    mut hunts: Query<&mut crate::game::macro_settings::hunt::Run>,
    query: Query<(Entity, &Experienced, Option<&StatPoints>), Changed<Experienced>>,
) {
    for (entity, exp, stats) in &query {
        for event in exp.experience_gains() {
            if let Ok(mut run)=hunts.get_mut(entity){run.gain(event.exp)}
            collector.send_update(Update::self_update(
                entity,
                ReceiveExperience {
                    exp_origin: event.from.map(|source| source.1.unique_id).unwrap_or(0),
                    experience: event.exp as u64,
                    sp: event.sp_exp,
                    unknown: if event.new_level.is_some() { 0x10 } else { 0 },
                    bonus_exp: None,
                    new_level: event.new_level.map(u32::from),
                    level_up_param: event.new_level.map(|_| 0),
                    stat_points: event.new_level.map(|_| event.stat_points.unwrap_or_else(|| stats.map_or(0, StatPoints::remaining_points))),
                },
            ));
        }
    }
}

#[test]
fn experience_packets_keep_each_level_and_point_balance_before_a_same_tick_death() {
    let mut app = App::new();
    app.init_resource::<SynchronizationCollector>()
        .add_message::<LevelUpEvent>()
        .add_systems(bevy::prelude::Update, crate::game::exp::reset_health_mana_on_level)
        .add_systems(PostUpdate, system_collect_exp_update);
    let stats = StatPoints::new(Player::for_test("hero").character.stats, 7);
    let id = app.world_mut().spawn((stats, Health::new(0), Mana::with_max(9))).id();
    let target = EntityReference(id, GameEntity { unique_id: 1, ref_id: 1 });
    let mut level = Leveled::new(137, 138);
    let mut xp = Experienced::default();
    // Recover 138, then earn 139 and 140 separately. Only the latter two award points.
    for reached in 138..=140 {
        xp.receive(100, 0, None);
        assert!(xp.try_level_up(100, &mut level));
        if reached > 138 {
            app.world_mut().write_message(LevelUpEvent { target, level: reached });
        }
    }
    xp.receive(0, 2, None);
    level.delevel();
    xp.restore(100);
    xp.lose(5, None);
    app.world_mut().entity_mut(id).insert((level, xp));
    app.update();

    let sent: Vec<_> = app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates()
        .into_iter().map(|update| {
            let Some(SelfUpdate::ReceiveExperience(packet)) = update.change_self else { panic!("expected 0x3056") };
            (packet.experience as i64, packet.sp, packet.unknown, packet.new_level, packet.level_up_param, packet.stat_points)
        }).collect();
    assert_eq!(sent, [
        (100, 0, 0x10, Some(138), Some(0), Some(7)),
        (100, 0, 0x10, Some(139), Some(0), Some(10)),
        (100, 0, 0x10, Some(140), Some(0), Some(13)),
        (0, 2, 0, None, None, None),
        (-5, 0, 0, None, None, None),
    ]);
}

pub(crate) fn system_collect_level_up(
    collector: Res<SynchronizationCollector>,
    mut level_up_events: MessageReader<LevelUpEvent>,
    mut query: Query<(
        Entity,
        &GameEntity,
        Option<&Player>,
        Option<&StatPoints>,
        Option<&PlayerInventory>,
        Option<&MasteryKnowledge>,
        Option<&ActiveStatusEffects>,
    )>,
) {
    for event in level_up_events.read() {
        let Ok((entity, game_entity, maybe_player, maybe_stats, maybe_inv, maybe_masteries, maybe_status)) =
            query.get_mut(event.target.0)
        else {
            continue;
        };

        let animation = LevelUpEffect {
            entity: game_entity.unique_id,
        };

        collector.send_update(Update::update_all(entity, animation));

        if let Some(stat_points) = maybe_stats {
            let update = build_character_stats_message(
                event.level,
                stat_points,
                maybe_inv,
                maybe_masteries,
                maybe_status,
            );
            collector.send_update(Update::self_update(entity, update));
        } else if let Some(player) = maybe_player {
            let stats = player.character.stats;
            let update = CharacterStatsMessage::new(
                1,
                1,
                1,
                1,
                0,
                0,
                10 + u16::from(event.level),
                10 + u16::from(event.level),
                stats.max_health(event.level),
                stats.max_mana(event.level),
                stats.strength(),
                stats.intelligence(),
            );
            collector.send_update(Update::self_update(entity, update));
        }
    }
}

pub(crate) fn collect_movement_transitions(
    #[cfg(feature = "riding-horses")] rides: Res<crate::game::mounts::Rides>,
    mut state_events: MessageReader<StateTransitionEvent>,
    collector: Res<SynchronizationCollector>,
    query: Query<(&GameEntity, &Position, Has<crate::comp::monster::Monster>, Has<Moving>)>,
) {
    for event in state_events.read() {
        let Ok((game_entity, pos, monster, moving)) = query.get(event.entity) else {
            continue;
        };
        #[cfg(feature = "riding-horses")]
        let game_entity = &rides.actor(event.entity, *game_entity);

        let posture = match (event.from, event.to) {
            (_, AgentState::Sitting) => Some(MovementTypeUpdate::Sitting),
            (AgentState::Sitting, AgentState::Dead) => None,
            (AgentState::Sitting, _) => Some(MovementTypeUpdate::Standing),
            _ => None,
        };
        if let Some(mode) = posture {
            tracing::debug!(uid = game_entity.unique_id, ?mode, "30BF posture changed");
            collector.send_update(Update::update_all(event.entity, EntityUpdateState {
                unique_id: game_entity.unique_id,
                update: UpdatedState::Movement(mode),
            }));
        }
        if let AgentState::Moving(from_target) = event.from {
            // Ghost Walk replaces the old route. The normal B021 stop would
            // put observers at the endpoint before their dash can play.
            if pos.dashed() && matches!(event.to, AgentState::Idle) {
                continue;
            }
            if !matches!(event.to, AgentState::Moving(_)) {
                if pos.route_interrupted() {
                    // collect_movement_update sends the position and stop together.
                    continue;
                }
                let reached_destination = match from_target {
                    MovementTarget::Location(dest) => {
                        let dx = pos.location().0.x - dest.0.x;
                        let dz = pos.location().0.y - dest.0.z;
                        (dx * dx + dz * dz) <= 16.0
                    },
                    MovementTarget::Direction(_) => false,
                };
                if monster && (moving || matches!(event.to, AgentState::Dead)) {
                    continue;
                }
                if !reached_destination {
                    // Verified in sro_client.exe v1.696 (0x00DCC93C & 0x00DCCB26..0x00DCCB48):
                    // StopMove with hasSource=0 ONLY halts the local player and is ignored for monsters/other
                    // entities, letting monsters keep walking away on screen while stopped on the server!
                    // For observers, send a zero-distance Location move with MovementSource at the exact
                    // stopped server coordinates so monsters halt immediately in sync with the server.
                    let local_cur = pos.position().to_local();
                    let self_stop = create_movement_packet(
                        game_entity,
                        MovementUpdate::StopMove(pos.rotation()),
                    );
                    let others_stop = create_movement_packet(
                        game_entity,
                        MovementUpdate::StartMove(local_cur, local_cur),
                    );
                    collector.send_update(Update {
                        source: event.entity,
                        change_self: Some(self_stop.into()),
                        change_others: Some(others_stop.into()),
                    });
                }
                if monster {
                    // Settle the observer's integer route at the precise server
                    // position, including after an early stop or a short chase.
                    collector.send_update(Update::others_update(event.entity, EntityMovementInterrupt {
                        entity_id: game_entity.unique_id, position: pos.as_protocol(),
                    }));
                }
            }
        }
    }
}

pub(crate) fn collect_movement_starts(
    #[cfg(feature = "riding-horses")] rides: Res<crate::game::mounts::Rides>,
    collector: Res<SynchronizationCollector>,
    navmesh: Res<crate::ext::Navmesh>,
    settings: Option<Res<crate::config::GameConfig>>,
    mut query: Query<(Entity, &GameEntity, &Position, &mut Moving), Or<(Added<Moving>, Changed<Moving>)>>,
) {
    for (entity, game_entity, pos, mut moving) in query.iter_mut() {
        #[cfg(feature = "riding-horses")]
        let game_entity = &rides.actor(entity, *game_entity);
        let (self_packet, others_packet) = match moving.parameter {
            MovementTarget::Location(dest) => {
                let local_dest = dest.to_local();
                let local_cur = pos.position().to_local();
                let self_pkt = create_movement_packet(
                    game_entity,
                    MovementUpdate::StartMove(local_cur, local_dest),
                );
                let others_pkt = create_movement_packet(
                    game_entity,
                    MovementUpdate::StartMove(local_cur, local_dest),
                );
                (self_pkt, others_pkt)
            },
            MovementTarget::Direction(direction) => {
                // Verified in sro_client.exe v1.696 (0x00DCCB08..0x00DCCB9D): 0xB021 with hasDest=0
                // only stops the entity instead of walking. Project a 400-unit forward waypoint along
                // `direction` as hasDest=1 (Location) and seamlessly refresh every 240 units so clicking
                // the sky walks infinitely without stutter.
                let dir_vec = {
                    use cgmath::{Deg, InnerSpace, Quaternion, Rotation3, Vector3};
                    use silkroad_game_base::Vector3Ext;
                    (Quaternion::from_angle_y(Deg(direction.0)) * Vector3::unit_x())
                        .to_flat_vec2()
                        .normalize()
                };
                let from = pos.location();
                let project = |distance: f32| from + dir_vec * distance;
                let closed = |point: silkroad_game_base::GlobalLocation| {
                    settings.as_ref().is_some_and(|game| game.disabled_regions.contains(&point.region().id()))
                        || navmesh.leaves_navmesh(from, point)
                };
                let mut proj_loc = project(400.);
                // Do not tell either client to run into a closed region.
                // Bound the waypoint to within one field unit of the last legal step.
                if closed(proj_loc) {
                    let (mut near, mut far) = (0., 400.);
                    while far - near > 0.5 {
                        let mid = (near + far) / 2.;
                        if closed(project(mid)) { far = mid; } else { near = mid; }
                    }
                    proj_loc = project(near);
                }
                let proj_y = navmesh
                    .footing(pos.position(), proj_loc)
                    .unwrap_or(pos.position().0.y);
                let mut local_dest = within_region(proj_loc.with_y(proj_y).to_local());
                local_dest.1 = local_dest.1.map(f32::round);
                // Remember the actual target without causing another B021 next tick.
                moving.bypass_change_detection().direction_waypoint = Some(local_dest.to_global());
                let local_cur = pos.position().to_local();
                let self_pkt = PlayerMovementResponse::new(
                    game_entity.unique_id,
                    crate::comp::pos::destination(local_dest),
                    None,
                );
                let others_pkt = create_movement_packet(
                    game_entity,
                    MovementUpdate::StartMove(local_cur, local_dest),
                );
                (self_pkt, others_pkt)
            },
        };
        collector.send_update(Update {
            source: entity,
            change_self: Some(self_packet.into()),
            change_others: Some(others_packet.into()),
        });
    }
}

pub(crate) fn collect_movement_update(
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
    collector: Res<SynchronizationCollector>,
    query: Query<(Entity, &GameEntity, &Position, Has<Idle>, Has<crate::comp::monster::Monster>, Has<Moving>), Changed<Position>>,
) {
    for (entity, game_entity, pos, idle, monster, moving) in &query {
        // A later input in the same tick may have replaced a click at our feet.
        if pos.route_interrupted() && moving {
            continue;
        }
        // A push can land while the victim is performing a skill.
        if !idle && !pos.route_interrupted() && !(monster && pos.needs_correction()) {
            continue;
        }
        if pos.dashed() {
            continue;
        }
        let update = if pos.stopped_at_wall() {
            // B023 puts a character down without asking for walls (00D8A210), so the own client
            // could end up inside of one. B021 has stopped it already.
            collector.send_update(Update::others_update(entity, EntityMovementInterrupt {
                entity_id: game_entity.unique_id,
                position: pos.as_protocol(),
            }));
            if pos.is_lost() {
                // The server never puts anybody inside a wall, so its own place is a safe one.
                #[cfg(feature = "riding-horses")]
                let game_entity = &rides.as_deref().map_or(*game_entity, |rides| rides.actor(entity, *game_entity));
                collector.send_update(Update::self_update(entity, EntityMovementInterrupt {
                    entity_id: game_entity.unique_id,
                    position: pos.as_protocol(),
                }));
            }
            continue;
        } else if pos.needs_correction() {
            // Stop the same actor that received the projected route, including a mount.
            #[cfg(feature = "riding-horses")]
            let game_entity = rides.as_deref().filter(|r| pos.route_interrupted() || r.on_transport(entity))
                .map_or(*game_entity, |r| r.actor(entity, *game_entity));
            if pos.route_interrupted() {
                // A heading alone can leave the client running to its old waypoint.
                collector.send_update(Update::update_all(entity, route_stop_packet(&game_entity, pos)));
            }
            let packet = EntityMovementInterrupt {
                entity_id: game_entity.unique_id,
                position: pos.as_protocol(),
            };
            // debug!("Sending movement interrupt. {}", game_entity.unique_id);
            collector.send_update(Update::update_all(entity, packet));
            continue;
        } else if pos.did_rotate() {
            MovementUpdate::Turn(pos.rotation())
        } else {
            continue;
        };

        // An idle turn must address the same vehicle as the preceding ride.
        #[cfg(feature = "riding-horses")]
        let game_entity = &rides.as_deref().map_or(*game_entity, |r| r.actor(entity, *game_entity));
        let packet = create_movement_packet(game_entity, update);
        collector.send_update(Update::update_all(entity, packet));
    }
}

fn route_stop_packet(actor: &GameEntity, pos: &Position) -> PlayerMovementResponse {
    let here = pos.position().to_local();
    create_movement_packet(actor, MovementUpdate::StartMove(here, within_region(here)))
}

fn within_region(mut target: LocalPosition) -> LocalPosition {
    // B021 rounds to whole units. 1919.8 would become 1920, in the next region.
    if !target.0.is_dungeon() {
        target.1.x = target.1.x.min(1919.0);
        target.1.z = target.1.z.min(1919.0);
    }
    target
}

#[cfg(test)]
#[test]
fn rejected_click_has_a_source_and_destination_on_the_road() {
    let place = silkroad_game_base::LocalPosition(24744u16.into(), cgmath::Vector3::new(1121., 0., 1919.8));
    let pos = Position::new(place.to_global(), silkroad_game_base::Heading(0.));
    let packet = route_stop_packet(&GameEntity { unique_id: 142, ref_id: 1 }, &pos);
    assert_eq!(packet.player_id, 142);
    assert!(packet.source_position.is_some());
    assert!(matches!(packet.destination, MovementDestination::Location { region: 24744, x: 1121, z: 1919, .. }));
}

fn create_movement_packet(entity: &GameEntity, update: MovementUpdate) -> PlayerMovementResponse {
    match update {
        MovementUpdate::StartMove(current, target) => PlayerMovementResponse::new(
            entity.unique_id,
            crate::comp::pos::destination(target),
            Some(crate::comp::pos::source(current)),
        ),
        MovementUpdate::StartMoveTowards(current, direction) => PlayerMovementResponse::new(
            entity.unique_id,
            MovementDestination::direction(true, direction.into()),
            Some(crate::comp::pos::source(current)),
        ),
        MovementUpdate::StopMove(heading) | MovementUpdate::Turn(heading) => PlayerMovementResponse::new(
            entity.unique_id,
            MovementDestination::direction(false, heading.into()),
            None,
        ),
    }
}

enum MovementUpdate {
    /// This entity has started moving from the given location towards the given target location.
    StartMove(LocalPosition, LocalPosition),
    /// This entity has started moving from the given location towards the given direction.
    StartMoveTowards(LocalPosition, Heading),
    /// This entity has finished its movement and stopped at the given location with the given rotation.
    StopMove(Heading),
    /// This entity has turned and is now facing the given direction.
    Turn(Heading),
}

pub(crate) fn collect_movement_speed_change(
    collector: Res<SynchronizationCollector>,
    query: Query<(Entity, &GameEntity, Ref<MovementState>), Changed<MovementState>>,
) {
    for (entity, game_entity, state) in query.iter() {
        if state.is_added() {
            continue;
        }

        let state = state.into_inner();

        let update = EntityUpdateState {
            unique_id: game_entity.unique_id,
            update: UpdatedState::Movement(match state.deref() {
                MovementSpeed::Running | MovementSpeed::Berserk => MovementTypeUpdate::Running,
                MovementSpeed::Walking => MovementTypeUpdate::Walking,
            }),
        };
        tracing::debug!(uid = game_entity.unique_id, pace = ?update.update, "30BF movement speed changed");
        collector.send_update(Update::update_all(entity, update));
    }
}

pub(crate) fn collect_pickup_animation(
    collector: Res<SynchronizationCollector>,
    query: Query<(Entity, &GameEntity, &Position, &PickingUp), Or<(Added<PickingUp>, Changed<PickingUp>)>>,
) {
    for (entity, game_entity, pos, pickup) in query.iter() {
        if let Some(cooldown) = &pickup.cooldown {
            // Maybe we could do better instead of relying on this being zero?
            if cooldown.elapsed().is_zero() {
                let update = PlayerPickupAnimation {
                    entity: game_entity.unique_id,
                    rotation: pos.rotation().into(),
                };
                collector.send_update(Update::update_all(entity, update));
            }
        }
    }
}

pub(crate) fn collect_deaths(
    collector: Res<SynchronizationCollector>,
    // The client learns the state of a structure through 385F.
    query: Query<(Entity, &GameEntity, Option<&Player>), (Added<Dead>, Without<crate::game::fortress::structures::Structure>)>,
) {
    for (entity, game_entity, player) in query.iter() {
        if player.is_some_and(|player| player.character.state != silkroad_game_base::SpawningState::Finished) {
            continue;
        }
        let update = EntityUpdateState::life(game_entity.unique_id, AliveState::Dead);
        collector.send_update(Update {
            source: entity,
            change_self: Some(update.into()),
            change_others: Some(update.into()),
        });
    }
}

pub(crate) fn collect_body_states(
    collector: Res<SynchronizationCollector>,
    invisible_query: Query<(Entity, &GameEntity), Added<Invisible>>,
    invincible_query: Query<(Entity, &GameEntity), Added<Invincible>>,
    mut visible: RemovedComponents<Invisible>,
    mut vulnerable: RemovedComponents<Invincible>,
    bodies: Query<(&GameEntity, Option<&Invisible>, Option<&Invincible>, Option<&ActiveStatusEffects>)>,
) {
    for (entity, game_entity) in invisible_query.iter() {
        let update = EntityUpdateState::body(game_entity.unique_id, BodyState::GMInvisible);
        collector.send_update(Update {
            source: entity,
            change_self: Some(update.into()),
            change_others: None, // TODO: we may need a way to include other players here
        });
    }

    for (entity, game_entity) in invincible_query.iter() {
        let update = EntityUpdateState::body(game_entity.unique_id, BodyState::GMInvincible);
        collector.send_update(Update {
            source: entity,
            change_self: Some(update.into()),
            change_others: Some(update.into()),
        });
    }

    for entity in visible.read().chain(vulnerable.read()) {
        if let Ok((game_entity, invisible, invincible, status)) = bodies.get(entity) {
            let state = if invisible.is_some() {
                BodyState::GMInvisible
            } else if invincible.is_some() {
                BodyState::GMInvincible
            } else {
                status.map_or(BodyState::None, stealth::body_state)
            };
            let update = EntityUpdateState::body(game_entity.unique_id, state);
            let update = if invisible.is_some() {
                Update::self_update(entity, update)
            } else {
                Update::update_all(entity, update)
            };
            collector.send_update(update);
        }
    }
}

pub(crate) fn collect_stat_changes(
    collector: Res<SynchronizationCollector>,
    query: Query<
        (
            Entity,
            &Leveled,
            &StatPoints,
            Option<&PlayerInventory>,
            Option<&MasteryKnowledge>,
            Option<&ActiveStatusEffects>,
        ),
        Changed<StatPoints>,
    >,
) {
    for (entity, level, stats, maybe_inv, maybe_masteries, maybe_status) in query.iter() {
        if stats.has_spent_points() {
            collector.send_update(Update {
                source: entity,
                change_self: Some(
                    build_character_stats_message(
                        level.current_level(),
                        stats,
                        maybe_inv,
                        maybe_masteries,
                        maybe_status,
                    )
                    .into(),
                ),
                change_others: None,
            })
        }

        if stats.has_gained_points() || stats.has_spent_points() {
            collector.send_update(Update {
                source: entity,
                change_self: Some(CharacterPointsUpdate::StatPoints(stats.remaining_points()).into()),
                change_others: None,
            });
        }
    }
}

pub(crate) fn collect_gold_changes(
    collector: Res<SynchronizationCollector>,
    query: Query<(Entity, &GoldPouch), Changed<GoldPouch>>,
) {
    for (entity, gold) in query.iter() {
        collector.send_update(Update::self_update(
            entity,
            CharacterPointsUpdate::Gold {
                amount: gold.amount(),
                display: true, // TODO: figure out when this should true and when false
            },
        ));
    }
}

pub(crate) fn collect_mastery_changes(
    collector: Res<SynchronizationCollector>,
    query: Query<(Entity, &MasteryKnowledge), Changed<MasteryKnowledge>>,
) {
    for (entity, mastery) in query.iter() {
        for mastery_ref in mastery.updated() {
            collector.send_update(Update::self_update(
                entity,
                LevelUpMasteryResponse::Success {
                    mastery: *mastery_ref,
                    new_level: mastery.level_of(*mastery_ref).unwrap_or(1),
                },
            ));
        }
    }
}
