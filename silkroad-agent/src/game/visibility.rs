use crate::agent::component::{Agent, MovementState};
use crate::agent::state::{Dead, MovementTarget, Moving};
use crate::game::recovery::{Recovery, ReturnGate};
use crate::comp::drop::Drop;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::{Invisible, Visibility};
use crate::comp::{EntityReference, GameEntity};
use crate::game::companions::raid::Cart;
use crate::game::player_activity::PlayerActivity;
use crate::game::stealth::{self, Detector, Hidden};
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::num_traits::Pow;
use silkroad_data::DataEntry;
use silkroad_definitions::{Region, TypeId};
use silkroad_game_base::{ItemTypeData, MovementSpeed};
use silkroad_navmesh::region::GridRegion;
use silkroad_protocol::community::GuildInformation;
use silkroad_protocol::inventory::CharacterSpawnEquipmentItem;
use silkroad_protocol::movement::{EntityMovementState, MovementType};
use silkroad_protocol::spawn::{
    take_unwritable, EntityTypeSpawnData, GroupEntitySpawnData, GroupEntitySpawnEnd, GroupEntitySpawnStart,
    GroupSpawnDataContent, GroupSpawnType,
};
use silkroad_protocol::world::{
    ActionState, ActiveBuffData, ActiveScroll, AliveState, BodyState, EntityState, InteractOptions, JobType,
    PlayerKillState, PvpCape,
};
use std::collections::{BTreeMap, HashSet};
use tracing::{instrument, trace};

static EMPTY_VEC: Vec<(Entity, &Position, &GameEntity, Option<&Hidden>)> = vec![];

/// Where to look for what somebody at this position sees in a region.
pub(crate) fn bucket(position: &Position, region: Region) -> (u32, Region) {
    (position.copy_number(), region)
}

#[instrument(level = "trace", skip_all)]
pub(crate) fn visibility_update(
    activity: Res<PlayerActivity>,
    origins: Query<&crate::comp::monster::SpawnedBy>,
    sides: Query<&super::contest::Contests>,
    parties: Option<Res<super::party::Parties>>,
    mut query: Query<(Entity, &GameEntity, &mut Visibility, &Position, Option<&Detector>), Without<Recovery>>,
    lookup: Query<(Entity, &Position, &GameEntity, Option<&Hidden>), (Without<Invisible>, Without<Recovery>, Without<Cart>, Without<super::companions::CombatPet>)>,
) {
    // All copies of a map share their regions, so each copy has its own groups.
    let grouped = lookup.iter().fold(
        BTreeMap::new(),
        |mut acc: BTreeMap<(u32, Region), Vec<(Entity, &Position, &GameEntity, Option<&Hidden>)>>, (entity, pos, game_entity, hidden)| {
            acc.entry(bucket(pos, pos.position().region()))
                .or_default()
                .push((entity, pos, game_entity, hidden));
            acc
        },
    );

    query.par_iter_mut().for_each(|(entity, game_entity, mut visibility, position, detector)| {
        let my_region = position.position().region();
        let close_regions = my_region.with_grid_neighbours();
        if close_regions.clone().any(|region| activity.is_region_active(&region)) {
            let entities_in_range: HashSet<EntityReference> = close_regions
                    .flat_map(|region| grouped.get(&bucket(position, region)).unwrap_or(&EMPTY_VEC))
                    .filter(|(other_entity, ..)| other_entity.index() != entity.index())
                    .filter(|(other, other_position, _, hidden)| {
                        if !super::arena::permits(origins.get(*other).ok(), sides.get(entity).ok())
                            || !super::arena::permits(origins.get(entity).ok(), sides.get(*other).ok()) {
                            return false;
                        }
                        let distance = position.distance_to(other_position);
                        distance < (visibility.visibility_radius.pow(2))
                            && hidden.is_none_or(|hidden| {
                                let friend = hidden.friend(*other);
                                friend == entity
                                    || hidden.found(detector, distance)
                                    || parties.as_ref().and_then(|parties| parties.members(entity))
                                        .is_some_and(|members| members.contains(&friend))
                            })
                    })
                .map(|(entity, _, game_entity, _)| EntityReference(*entity, **game_entity))
                .collect();

            let removed: Vec<EntityReference> = visibility
                .entities_in_radius
                .difference(&entities_in_range)
                .copied()
                .collect();
            let added: Vec<EntityReference> = entities_in_range
                .difference(&visibility.entities_in_radius)
                .copied()
                .collect();

            for reference in removed.iter() {
                trace!(player = ?game_entity.unique_id, "Removed entity {} from visibility.", reference.1.unique_id);
                visibility.entities_in_radius.remove(reference);
            }

            for reference in added.iter() {
                trace!(player = ?game_entity.unique_id, "Added entity {} to visibility.", reference.1.unique_id);
                visibility.entities_in_radius.insert(*reference);
            }

            visibility.added_entities.extend(added);
            visibility.removed_entities.extend(removed);
        }
    });
}

pub(crate) fn player_visibility_update(
    protected: Query<(), With<super::arrival::Untouchable>>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<super::mounts::Rides>>,
    plates: Res<crate::chat::guild_extras::Plates>,
    guilds: Res<crate::chat::guild::Directory>,
    parties: Res<super::party::Parties>,
    settings: Option<Res<crate::config::GameConfig>>,
    time: Option<Res<Time>>,
    mut query: Query<(Entity, &Client, &GameEntity, &Player, &mut Visibility, super::jobs::Dress), Without<Recovery>>,
    lookup: Query<
        (
            &Position,
            Option<&PlayerInventory>,
            Option<&Agent>,
            Option<&Player>,
            Option<&Monster>,
            Option<(&Drop, Option<&super::drop::QuestOwnerName>)>,
            Option<&NPC>,
            (Has<ReturnGate>, Option<&super::instance::HoleGate>),
            Has<Dead>,
            Option<Ref<Moving>>,
            Has<crate::agent::state::Sitting>,
            Option<&MovementState>,
            Option<&ActiveStatusEffects>,
            Option<&crate::comp::player::Buffed>,
            (super::jobs::Dress, Option<&crate::game::free_pvp::FreePvp>, Option<&crate::game::stall::StallBanner>, Option<&crate::comp::exp::Leveled>, Option<&super::titles::Titles>, Option<&super::ground::GroundSkill>, Option<(&super::fortress::structures::Structure, &crate::comp::Health)>, Option<&super::hwan::BerserkLevel>, Option<&super::disguise::Disguise>, Option<&super::arena::Contestant>, Option<&super::quest::Captive>, Option<&super::fortress::guards::Guard>, Option<&super::mercenaries::Mercenary>, Option<&super::instance::Escort>, Option<(&super::instance::stone::GuardianStone, &crate::comp::Health)>),
        ),
        (Without<Invisible>, Without<Recovery>),
    >,
) {
    for (viewer, client, player, account, mut visibility, viewer_dress) in query.iter_mut() {
        let mut spawns = Vec::new();
        let mut announced = Vec::new();
        let mut appearances = Vec::new();
        let mut routes = Vec::new();
        let ready = account.character.state == silkroad_game_base::SpawningState::Finished;
        let mut states = Vec::new();
        let mut skipped = Vec::new();
        for reference in visibility.added_entities.iter() {
            let added = reference.0;
            let entity = reference.1;
            if let Ok((pos, inventory_opt, agent_opt, player_opt, monster_opt, item_opt, npc_opt, (gate, hole), dead, moving, seated, speed, status_opt, consumables, (dress, pvp, stall, level, titles, ground, structure, berserk, disguise, contestant, captive, guard, mercenary, escort, stone))) =
                lookup.get(added)
            {
                let before = spawns.len();
                let spawn_motion = || {
                    let mode = match speed.map(|speed| **speed) {
                        Some(MovementSpeed::Walking) => MovementType::Walking,
                        _ => MovementType::Running,
                    };
                    let destination = moving.as_deref().filter(|_| !dead).and_then(|motion| match motion.parameter {
                        MovementTarget::Location(end) => Some(end),
                        // A new observer missed the B021 that started this leg.
                        MovementTarget::Direction(_) => motion.direction_waypoint,
                    });
                    match destination {
                        Some(end) => crate::comp::pos::seen_moving(mode, end.to_local()),
                        None => EntityMovementState::standing(mode, 0, pos.rotation().into()),
                    }
                };
                if let Some((player, agent)) = player_opt.zip(agent_opt) {
                    // The native observer can leave a runner standing even with a moving
                    // spawn. Start the remaining leg after the group is complete. A new
                    // or refreshed leg already goes out in normal movement distribution.
                    #[cfg(feature = "riding-horses")]
                    let on_foot = !rides.as_ref().is_some_and(|rides| rides.mounted(added));
                    #[cfg(not(feature = "riding-horses"))]
                    let on_foot = true;
                    if let Some(end) = moving.as_ref()
                        .filter(|run| ready && on_foot && !dead && !run.is_changed())
                        .and_then(|run| run.direction_waypoint)
                    {
                        routes.push(silkroad_protocol::movement::PlayerMovementResponse::new(
                            entity.unique_id,
                            crate::comp::pos::destination(end.to_local()),
                            Some(crate::comp::pos::source(pos.position().to_local())),
                        ));
                    }
                    let teams = super::arena::TeamMarks::of(contestant);
                    if let Some(flags) = player.preferences.appearance {
                        appearances.push(silkroad_protocol::world::AppearanceUpdate { uid: entity.unique_id, flags });
                    }
                    let mut state = entity_state_from_agent(agent, dead, status_opt, entity.unique_id);
                    if protected.contains(added) && state.body_state == BodyState::None {
                        state.body_state = BodyState::Untouchable;
                    }
                    state.berserk_speed = EntityState::NORMAL_PLAYER_ACTION_DURATION;
                    if let Some(items)=consumables {
                        if let Some(b)=&items.speed_drug {state.active_buffs.push(ActiveBuffData::new(b.skill_id,b.token));}
                        if let Some(b)=&items.flower_buff {state.active_buffs.push(ActiveBuffData::new(b.skill_id,b.token));}
                    }
                    announced.extend(state.active_buffs.iter().map(|buff| buff.token));
                    if seated && !dead {
                        state.action_state = ActionState::Sitting;
                    }
                    let items = inventory_opt
                        .map(|inv| {
                            inv.equipment_items()
                                .filter(|(slot, _)| super::avatars::cell((*slot).into()).is_none())
                                .map(|(_, item)| {
                                    CharacterSpawnEquipmentItem::new(
                                        item.reference.ref_id(),
                                        item.upgrade_level(),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let (guild_name, guild_information) = plates.spawn_fields(added, guilds.0.get(&added));
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::character(
                        entity.ref_id,
                        player.character.scale,
                        berserk.map_or(0, |berserk| berserk.0),
                        pvp.map_or(PvpCape::None, |pvp| pvp.cape()),
                        player.character.beginner_mark,
                        inventory_opt.map(|inv| inv.size() as u8).unwrap_or(0),
                        items,
                        5,
                        inventory_opt.map(|inv| super::avatars::visible(inv)).unwrap_or_default(),
                        disguise.and_then(|disguise| disguise.shown(status_opt)),
                        entity.unique_id,
                        pos.as_protocol(),
                        spawn_motion(),
                        state,
                        dress.public_name(&player.character.name),
                        PlayerKillState::None,
                        guild_name,
                        guild_information,
                    )
                    .with_level(level.map_or(1, |level| level.current_level()))
                    .with_title(titles.map_or(0, |titles| titles.worn()))
                    .with_countdown(pvp.zip(time.as_deref()).map_or(0, |(pvp, time)| pvp.countdown(time.elapsed())))
                    .with_teams(teams.battle, teams.capture)
                    .with_stall(stall.map(|banner| banner.0.clone()))));
                } else if let Some((guard, agent)) = guard.filter(|guard| guard.is_soldier()).zip(agent_opt) {
                    let state = entity_state_from_agent(agent, dead, status_opt, entity.unique_id);
                    announced.extend(state.active_buffs.iter().map(|buff| buff.token));
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::guard(
                        entity.ref_id,
                        entity.unique_id,
                        pos.as_protocol(),
                        spawn_motion(),
                        state,
                        (guard.guild, guard.name.clone()),
                    )));
                } else if let Some((monster, agent)) = monster_opt.zip(agent_opt) {
                    let state = entity_state_from_agent(agent, dead, status_opt, entity.unique_id);
                    announced.extend(state.active_buffs.iter().map(|buff| buff.token));
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::monster(
                        entity.ref_id,
                        entity.unique_id,
                        pos.as_protocol(),
                        spawn_motion(),
                        state,
                        // Somehow doesn't matter right now *shrug*
                        InteractOptions::None,
                        monster.rarity,
                        0,
                    )));
                } else if let Some((drop, label)) = item_opt {
                    spawns.push(GroupSpawnDataContent::spawn(spawndata_from_item(
                        entity, pos, drop, drop_owner(drop, viewer, player, account, &parties),
                        label.map(|name| name.0.as_str()).or(drop.trader.as_deref()).unwrap_or_default(),
                    )));
                } else if let Some(ground) = ground {
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::skill_object(
                        ground.skill.ref_id, entity.unique_id, pos.as_protocol(),
                    )));
                } else if let Some(hole) = hole {
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::hole_gate(
                        entity.unique_id, pos.as_protocol(), hole.owner.clone(), hole.item(),
                    )));
                } else if gate {
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::TeleportGate {
                        ref_id: entity.ref_id,
                        unique_id: entity.unique_id,
                        position: pos.as_protocol(),
                        structure_flags: [0; 3],
                        state: 1,
                        runtime_data: [0; 2],
                    }));
                } else if let Some((mercenary, agent)) = mercenary.zip(agent_opt) {
                    let owner = &mercenary.owner;
                    let master = lookup.get(owner.0).ok().and_then(|(_, _, _, player, .., (dress, ..))| {
                        player.map(|player| (dress.public_name(&player.character.name), dress.side().map_or(0, |side| side as u8)))
                    });
                    let (owner_name, owner_job) = master.unwrap_or_default();
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::GuildSoldier {
                        ref_id: entity.ref_id,
                        unique_id: entity.unique_id,
                        position: pos.as_protocol(),
                        movement: spawn_motion(),
                        entity_state: entity_state_from_agent(agent, dead, None, entity.unique_id),
                        interaction_options: InteractOptions::None,
                        owner_name,
                        owner_job,
                        state: 0,
                        body: owner.1.ref_id,
                        owner: owner.1.unique_id,
                        spawn_event: None,
                    }));
                } else if let Some((captive, agent)) = captive.zip(agent_opt) {
                    let owner = &captive.owner;
                    let name = lookup.get(owner.0).ok().and_then(|(_, _, _, player, .., (dress, ..))| {
                        player.map(|player| dress.public_name(&player.character.name))
                    });
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::Captive {
                        ref_id: entity.ref_id,
                        unique_id: entity.unique_id,
                        position: pos.as_protocol(),
                        movement: spawn_motion(),
                        entity_state: entity_state_from_agent(agent, dead, None, entity.unique_id),
                        interaction_options: InteractOptions::None,
                        owner_name: name.unwrap_or_default(),
                        owner: owner.1.unique_id,
                        spawn_event: None,
                    }));
                } else if let Some((escort, agent)) = escort.zip(agent_opt) {
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::Escort {
                        ref_id: entity.ref_id,
                        unique_id: entity.unique_id,
                        position: pos.as_protocol(),
                        movement: spawn_motion(),
                        entity_state: entity_state_from_agent(agent, dead, None, entity.unique_id),
                        interaction_options: InteractOptions::None,
                        owner: escort.owner.1.unique_id,
                        spawn_event: None,
                    }));
                } else if let Some(((_, health), agent)) = stone.zip(agent_opt) {
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::GuardianStone {
                        ref_id: entity.ref_id,
                        health: health.current_health,
                        unique_id: entity.unique_id,
                        position: pos.as_protocol(),
                        movement: spawn_motion(),
                        entity_state: entity_state_from_agent(agent, dead, None, entity.unique_id),
                        interaction_options: InteractOptions::None,
                        spawn_event: None,
                    }));
                } else if let Some(((structure, health), agent)) = structure.zip(agent_opt) {
                    let mut position = pos.as_protocol();
                    position.heading = structure.heading;
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::structure(
                        entity.ref_id,
                        health.current_health,
                        structure.id,
                        structure.state,
                        entity.unique_id,
                        position,
                        EntityMovementState::standing(MovementType::Running, 0, structure.heading),
                        // Its own state says whether it fell.
                        entity_state_from_agent(agent, false, None, entity.unique_id),
                        structure.camp_guild(),
                    )));
                } else if let Some((npc, agent)) = npc_opt.zip(agent_opt) {
                    let mut position = pos.as_protocol();
                    position.heading = npc.raw_heading;
                    let movement = EntityMovementState::standing(MovementType::Running, 0, npc.raw_heading);
                    let model = settings.as_ref().filter(|c| c.systems.jobs && c.systems.companions)
                        .map_or(entity.ref_id, |c| super::jobs::merchants::catalog(
                            entity.ref_id, viewer_dress.shop_side(entity.ref_id), c.systems.job_robbery,
                        ));
                    spawns.push(GroupSpawnDataContent::spawn(EntityTypeSpawnData::npc(
                        model,
                        entity.unique_id,
                        position,
                        movement,
                        entity_state_from_agent(agent, dead, None, entity.unique_id),
                        InteractOptions::None,
                    )));
                }
                if spawns.len() == before {
                    skipped.push(*reference);
                } else if let Some(status) = status_opt.filter(|status| !dead && status.bad_status.bitmask_u32() != 0) {
                    // The spawn has no field for burns, poison and the like.
                    states.push(status.bars_update(entity.unique_id));
                }
            } else {
                skipped.push(*reference);
            }
        }

        visibility.unannounced.extend(skipped);
        for (unique_id, ref_id) in take_unwritable(&mut spawns) {
            tracing::error!(unique_id, ref_id, "This object has no spawn message, so the client does not see it");
            // These follow-ups were queued before the group was serialized.
            // Neither 3057 nor B402 creates the actor it refers to.
            states.retain(|update| update.unique_id != unique_id);
            appearances.retain(|update| update.uid != unique_id);
            routes.retain(|route| route.player_id != unique_id);
            let visibility = &mut *visibility;
            let lost = visibility.added_entities.iter().filter(|added| added.1.unique_id == unique_id);
            visibility.unannounced.extend(lost);
        }
        send_group_spawn_packet(client, GroupSpawnType::Spawn, spawns);
        for route in routes {
            client.send(route);
        }
        visibility.announced_buffs.extend(announced);
        for update in states {
            client.send(update);
        }
        // The native client resolves the actor immediately when reading B402.
        for update in appearances {
            client.send(update);
        }

        let mut despawns = Vec::new();
        let seen = &mut *visibility;
        for reference in seen.removed_entities.iter() {
            // An attack can be queued before visibility and sent after this group.
            // Retain even a skipped spawn's ID until distribution ends.
            seen.retired.insert(reference.1.unique_id);
            if seen.unannounced.remove(reference) {
                continue;
            }
            despawns.push(GroupSpawnDataContent::despawn(reference.1.unique_id));
        }

        send_group_spawn_packet(client, GroupSpawnType::Despawn, despawns);

        visibility.added_entities.clear();
        visibility.removed_entities.clear();
    }
}

fn entity_state_from_agent(
    agent: &Agent,
    dead: bool,
    status: Option<&ActiveStatusEffects>,
    bearer: u32,
) -> EntityState {
    let active_buffs = status
        .map(|s| {
            s.buffs
                .iter()
                .map(|b| ActiveBuffData::new(b.skill_id, b.token).owned(b.origin.caster == bearer))
                .collect()
        })
        .unwrap_or_default();
    EntityState {
        alive: if dead { AliveState::Dead } else { AliveState::Alive },
        unknown1: 0,
        action_state: ActionState::None,
        body_state: status.map_or(BodyState::None, stealth::body_state),
        unknown2: 0,
        walk_speed: agent.walking_speed,
        run_speed: agent.running_speed,
        berserk_speed: agent.berserk_speed,
        active_buffs,
    }
}

// 00D38280 retains the owner for the pickup filter (0075BA40) even after
// unlocking the pile locally. The client compares it with its own ID from
// 3013, which is the unique ID.
pub(super) fn drop_owner(drop: &Drop, viewer: Entity, object: &GameEntity, player: &Player, parties: &super::party::Parties) -> Option<u32> {
    // Shared items have no individual owner, but are still reserved. Sending
    // them as public hides them from pets with public pickup switched off.
    let allowed = if let Some(party) = drop.shared_party.filter(|&id| parties.active_loot_party(id)) {
        parties.loot_party(viewer) == Some(party)
    } else {
        drop.owner?;
        crate::agent::system::may_pick_up(drop, viewer, object, player.character.id, parties)
    };
    Some(if allowed { object.unique_id } else { u32::MAX })
}

fn spawndata_from_item(
    entity: GameEntity,
    pos: &Position,
    drop: &Drop,
    owner: Option<u32>,
    owner_name: &str,
) -> EntityTypeSpawnData {
    match drop.item.type_data {
        ItemTypeData::Equipment { upgrade_level, .. } => EntityTypeSpawnData::equipable_item(
            entity.ref_id,
            upgrade_level,
            entity.unique_id,
            pos.as_protocol(),
            owner,
            0,
        ),
        ItemTypeData::COS | ItemTypeData::Consumable { .. } => EntityTypeSpawnData::consumable_item(
            entity.ref_id,
            entity.unique_id,
            pos.as_protocol(),
            owner,
            0,
        )
        .with_owner_name(owner_name),
        ItemTypeData::Gold { amount } => EntityTypeSpawnData::gold(
            entity.ref_id,
            amount,
            entity.unique_id,
            pos.as_protocol(),
            owner,
            0,
        ),
    }
}

pub(crate) fn clear_visibility(mut query: Query<(&mut Visibility, Has<Player>)>) {
    for (mut visibility, is_player) in query.iter_mut() {
        visibility.announced_buffs.clear();
        visibility.retired.clear();
        if !is_player {
            visibility.added_entities.clear();
            visibility.removed_entities.clear();
        }
    }
}

/// Empties the view before 34B5 and takes every fighter in it off the client first.
/// On 34B5 the client deletes its characters one by one (00D35980) and plays the rest
/// of an unfinished attack of each (006D5440, 00A222A0). If its own character is gone
/// by then, 0085B260 reads it all the same and the client crashes at 009DC90A.
pub(crate) fn leave_world(client: &Client, view: &mut Visibility) {
    let gone = fighters(view, |ref_id| {
        WorldData::characters().find_id(ref_id).is_some_and(|character| {
            matches!(character.common.type_id, TypeId(1, 1, ..) | TypeId(1, 2, 1, _))
        })
    });
    send_group_spawn_packet(client, GroupSpawnType::Despawn, gone);
    *view = Visibility::with_radius(view.visibility_radius);
}

/// Those that the client has, also if their despawn is still waiting.
fn fighters(view: &Visibility, fights: impl Fn(u32) -> bool) -> Vec<GroupSpawnDataContent> {
    let unknown = |one: &EntityReference| view.unannounced.contains(one) || view.added_entities.contains(one);
    let known: HashSet<u32> = view.entities_in_radius.iter().chain(&view.removed_entities)
        .filter(|one| !unknown(one) && fights(one.1.ref_id))
        .map(|one| one.1.unique_id)
        .collect();
    known.into_iter().map(GroupSpawnDataContent::despawn).collect()
}

#[cfg(test)]
#[test]
fn only_fighters_that_the_client_has_leave_before_a_reset() {
    const MONSTER: u32 = 1;
    const NPC: u32 = 2;
    let one = |uid, ref_id| EntityReference(Entity::from_raw_u32(uid).unwrap(), GameEntity { unique_id: uid, ref_id });
    let mut view = Visibility::with_radius(500.);
    view.entities_in_radius.extend([one(1, MONSTER), one(2, NPC), one(3, MONSTER), one(4, MONSTER)]);
    view.added_entities.push(one(3, MONSTER));
    view.unannounced.insert(one(4, MONSTER));
    view.removed_entities.extend([one(5, MONSTER), one(1, MONSTER)]);
    let mut gone: Vec<_> = fighters(&view, |ref_id| ref_id == MONSTER).into_iter().map(|row| match row {
        GroupSpawnDataContent::Despawn { id } => id,
        _ => panic!("a despawn"),
    }).collect();
    gone.sort_unstable();
    assert_eq!(gone, [1, 5]);
}

fn send_group_spawn_packet(client: &Client, mode: GroupSpawnType, spawns: Vec<GroupSpawnDataContent>) {
    if !spawns.is_empty() {
        client.send(GroupEntitySpawnStart::new(mode, spawns.len() as u16));
        client.send(GroupEntitySpawnData::new(spawns));
        client.send(GroupEntitySpawnEnd);
    }
}

#[cfg(test)]
#[path = "buff_icon_tests.rs"]
mod buff_icon_tests;

#[cfg(test)]
#[path = "unannounced_tests.rs"]
mod unannounced_tests;
