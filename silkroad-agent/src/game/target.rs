use crate::comp::exp::Leveled;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::ext::Navmesh;
use crate::game::chest::{on_npc_storage_talk, AccountChest};
use crate::game::quest::QuestSession;
use crate::game::recovery::{available_return_point, has_city_route, ReturnGate};
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use derive_more::Deref;
use silkroad_protocol::world::{
    NpcTalkRequest, NpcTalkResponse, TargetEntity, TargetEntityError, TargetEntityResponse, TargetEntityResult,
    UnTargetEntity, UnTargetEntityResponse, GATE_MENU_BIT_RETURN_POINT, GATE_MENU_BIT_TRAVEL, NPC_OPTION_STORAGE,
    NPC_MENU_BIT_AVATAR_MAGIC, NPC_OPTION_TALK_END, NPC_SHOP_OPTION,
};

use super::withdrawal::ClientWindows;

pub(crate) const MAX_TARGET_DISTANCE: f32 = 500. * 500.;

#[derive(Component, Deref)]
#[component(storage = "SparseSet")]
pub(crate) struct Target(Entity);

/// Present only while a validated NPC shop dialogue is open.
#[derive(Component)]
pub(crate) struct OpenShop(pub Entity);

/// 1.696 closes the dialogue with 704B(uid) just before 7046(uid, shop or storage).
/// Across ticks allow one handoff for the exact merchant whose menu closed.
#[derive(Component)]
pub(crate) struct ShopTransition(Entity, std::time::Duration);

fn transfers_menu(option: u8) -> bool {
    // 1.696 closes the blacksmith dialogue before asking for the avatar window too.
    matches!(option, NPC_SHOP_OPTION | NPC_OPTION_STORAGE | NPC_MENU_BIT_AVATAR_MAGIC
        | silkroad_protocol::world::NPC_OPTION_WITHDRAW_SKILL)
}

// The same per-player permissions govern the displayed menu and 7046.
// Travel and arena registration have separate requests and eligibility checks.
fn service_mask(
    mut mask: u64,
    model: Option<&GameEntity>,
    side: Option<silkroad_protocol::world::JobType>,
    settings: Option<&crate::config::GameConfig>,
) -> u64 {
    if let Some(model) = model {
        mask = super::jobs::merchants::menu(mask, model.ref_id, side, settings.is_some_and(|c| c.systems.job_robbery));
    }
    if !settings.is_some_and(|c| c.systems.renaming) {
        mask &= !silkroad_protocol::renaming::NPC_MENU_MASK;
    }
    if !settings.is_some_and(|c| c.systems.jobs) {
        mask &= !(1 << silkroad_protocol::renaming::NPC_MENU_BIT_JOB_ALIAS);
    }
    mask
}

impl ShopTransition {
    fn permits(&self, merchant: Entity, now: std::time::Duration) -> bool {
        self.0 == merchant && now.checked_sub(self.1).is_some_and(|dt| dt.as_millis() < 350)
    }
}

impl Target {
    #[cfg(test)]
    pub(crate) fn for_test(entity: Entity) -> Self {
        Target(entity)
    }

    pub(super) fn new(entity: Entity) -> Self {
        Target(entity)
    }

    pub fn entity(&self) -> Entity {
        self.0
    }
}

/// The levels that may use the ways of a gate.
fn gate_levels(gate: u16, max_level: u8) -> (u32, u32) {
    let links = || crate::world::WorldData::gate_links().iter().filter(|link| link.source_id == gate);
    let world = links().map(|link| super::late_areas::lowest_level(link.target_id)).min().unwrap_or(1);
    let (lowest, highest) = links().find_map(|link| link.levels()).unwrap_or((world.into(), max_level.into()));
    let level = |level: i32| level.clamp(1, max_level.into()) as u32;
    (level(lowest), level(highest))
}

/// The options that a teleport building shows.
pub(super) fn gate_menu(gate: &ReturnGate, level: u8, navmesh: &Navmesh, settings: &crate::config::GameConfig) -> u64 {
    let mut menu = 1u64 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END;
    if crate::game::instance::leads_inside(gate.teleport_id, settings) {
        // It is no return point.
        return menu | 1u64 << GATE_MENU_BIT_TRAVEL;
    }
    if available_return_point(gate.teleport_id, navmesh).is_some() {
        menu |= 1u64 << GATE_MENU_BIT_RETURN_POINT;
    }
    if has_city_route(gate.teleport_id, level, settings.max_level, navmesh, &settings.disabled_regions) {
        menu |= 1u64 << GATE_MENU_BIT_TRAVEL;
    }
    menu
}

pub(crate) fn player_update_target(
    time: Res<Time<Real>>,
    mut query: Query<(
        Entity,
        &Client,
        &Position,
        Option<&Target>,
        &Leveled,
        Option<&mut AccountChest>,
        Has<OpenShop>,
        super::jobs::Dress,
    )>,
    mut cmd: Commands,
    lookup: Res<EntityLookup>,
    navmesh: Res<Navmesh>,
    settings: Res<crate::config::GameConfig>,
    target_lookup: Query<(
        &Position,
        Option<&Health>,
        Option<&Monster>,
        Option<&NPC>,
        Option<&Player>,
        Option<&ReturnGate>,
        Has<super::companions::raid::Cart>,
        Option<&GameEntity>,
        (Has<crate::game::fortress::structures::Structure>, Option<&crate::game::fortress::guards::Guard>, Has<crate::game::instance::stone::GuardianStone>),
        Option<&crate::game::egypt_temple::Board>,
        Option<&crate::game::instance::HoleGate>,
    )>,
    fortresses: crate::game::fortress::Menus,
    mut conversations: Query<&mut QuestSession>,
    mut reader_target: MessageReader<PlayerInputEvent<TargetEntity>>,
    mut reader_untarget: MessageReader<PlayerInputEvent<UnTargetEntity>>,
    mut talks: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    mut arenas: super::arena::Menus,
    sight: super::stealth::Sight,
    mut tomb: crate::game::instance::TombClicks,
    states: Query<&crate::comp::status::ActiveStatusEffects>,
) {
    let mut just_clicked = std::collections::HashSet::new();
    // The 1.696 store can close the dialogue and request the shop in the
    // same input batch. Keep only the selection, never the old OpenShop.
    let opening: Vec<_> = talks.read().filter(|e| transfers_menu(e.input.option))
        .map(|e| (e.player, e.input.unique_id)).collect();
    for event in reader_target.read() {
        let Ok((entity, client, pos, _, level, chest, _, dress)) = query.get_mut(event.player) else {
            continue;
        };

        // The click before this one gets its answer first, so the last answer belongs to the last click.
        let earlier = tomb.take(entity);
        if earlier.is_some() {
            crate::game::instance::refuse(client);
        }
        if let Ok(mut session) = conversations.get_mut(entity) {
            session.end_conversation();
        }
        if let Some(mut chest) = chest {
            chest.set_open_npc(None);
        }
        cmd.entity(entity).try_remove::<(OpenShop, ShopTransition)>();
        let target = &event.input;
        tracing::info!(player = ?entity, target = target.unique_id, "7045 selection");
        // The answer for a hidden player is the same as for one that does not exist.
        if let Some(target_entity) = lookup.get_entity_for_id(target.unique_id).filter(|&other| sight.can_see(entity, other)
            // "You cannot select or attack the target you fear."
            && !states.get(entity).is_ok_and(|own| own.bad_status.fears(target.unique_id))) {
            if let Ok((target_pos, health, monster, npc, player, gate, cart, model, (structure, guard, stone), board, hole)) = target_lookup.get(target_entity) {
                let distance = target_pos.gap_to(pos);
                tracing::info!(meters = distance.sqrt() / 10., mob = monster.is_some(), hp = ?health.map(|h| h.current_health), "target lookup");
                if distance >= MAX_TARGET_DISTANCE {
                    // Is this an adequate response?
                    client.send(TargetEntityResponse::new(TargetEntityResult::failure(
                        TargetEntityError::InvalidTarget,
                    )));
                    continue;
                }

                if arenas.takes_click(entity, target_entity) {
                    // The client waits for an answer. This one opens no window (0x0885120),
                    // so the next click on the same object works.
                    client.send(TargetEntityResponse::new(TargetEntityResult::failure(TargetEntityError::InvalidTarget)));
                    continue;
                }

                if let Some(hole) = hole {
                    let character = target_lookup.get(entity).ok().and_then(|row| row.4).map(|player| player.character.id);
                    let Some(rows) = character.and_then(|character| hole.rows(character)) else {
                        client.send(TargetEntityResponse::new(TargetEntityResult::failure(TargetEntityError::InvalidTarget)));
                        continue;
                    };
                    let menu = 1 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END;
                    client.send(TargetEntityResponse::new(
                        TargetEntityResult::success_teleport_gate(target.unique_id, menu, None).with_gate_rows(rows),
                    ));
                    ClientWindows::dialogue_shown(&mut cmd, entity);
                    cmd.entity(entity).try_insert(Target(target_entity));
                    continue;
                }
                if let Some(gate) = gate {
                    if model.is_some_and(|model| model.ref_id == silkroad_protocol::world::TOMB_GATE_BUILDING) {
                        // The answer has the entries of this character. `answer_clicks` sends it.
                        let character = target_lookup.get(entity).ok().and_then(|row| row.4).map(|player| player.character.id);
                        let building = (target.unique_id, target_entity);
                        if character.is_some_and(|id| tomb.wait(entity, id, building, earlier, time.elapsed())) {
                            just_clicked.insert(entity);
                        } else {
                            crate::game::instance::refuse(client);
                        }
                        continue;
                    }
                    let menu = gate_menu(gate, level.current_level(), &navmesh, &settings);
                    let mut reply = TargetEntityResult::success_teleport_gate(
                        target.unique_id,
                        menu,
                        gate.has_tax.then_some(0),
                    );
                    if model.is_some_and(|model| silkroad_protocol::world::TEMPLE_GATES.contains(&model.ref_id)) {
                        // The client shows the numbers from 30 on.
                        reply = reply.with_gate_crowd(0, 0);
                    }
                    if model.is_some_and(|model| model.ref_id == silkroad_protocol::world::ROC_GATE_BUILDING) {
                        let (lowest, highest) = gate_levels(gate.teleport_id, settings.max_level);
                        reply = reply.with_gate_levels(lowest, highest);
                    }
                    if let Some(board) = board {
                        reply = board.complete(reply);
                    }
                    client.send(TargetEntityResponse::new(reply));
                    ClientWindows::dialogue_shown(&mut cmd, entity);
                    cmd.entity(entity).try_insert(Target(target_entity));
                    continue;
                }
                if let Some(health) = health.filter(|_| stone) {
                    let result = TargetEntityResult::success_guardian_stone(target.unique_id, health.current_health);
                    client.send(TargetEntityResponse::new(result));
                    ClientWindows::dialogue_shown(&mut cmd, entity);
                    cmd.entity(entity).try_insert(Target(target_entity));
                    continue;
                }
                if let Some(health) = health.filter(|_| cart || structure || guard.is_some_and(|guard| guard.is_soldier())) {
                    // 00DC6520 reads the health and the menu options, without the monster's extra u32.
                    let result = TargetEntityResult::success_transport(target.unique_id, health.current_health);
                    client.send(TargetEntityResponse::new(result));
                    ClientWindows::dialogue_shown(&mut cmd, entity);
                    cmd.entity(entity).try_insert(Target(target_entity));
                    continue;
                }
                match (health, monster, npc, player) {
                    (Some(health), Some(_), _, _) => {
                        client.send(TargetEntityResponse::new(TargetEntityResult::success_monster(
                            target.unique_id,
                            health.current_health,
                        )));
                    },
                    (_, _, Some(npc), _) => {
                        let mut mask = service_mask(npc.option_mask, model, model.and_then(|m| dress.shop_side(m.ref_id)), Some(&settings));
                        if npc.travel.is_some_and(|source| has_city_route(
                            source, level.current_level(), settings.max_level, &navmesh, &settings.disabled_regions,
                        )) {
                            mask |= 1u64 << GATE_MENU_BIT_TRAVEL;
                        }
                        if model.is_some_and(|model| crate::game::instance::guides_inside(model.ref_id, &settings)) {
                            mask |= 1u64 << GATE_MENU_BIT_TRAVEL;
                        }
                        tracing::info!(uid = target.unique_id, menu = ?npc.menu, mask, "B045 NPC menu");
                        let shop = model.map_or(0, |model| model.ref_id);
                        let tax = fortresses.tax(shop);
                        let mut menu = arenas.menu(entity, target_entity, mask);
                        if mask & (1 << silkroad_protocol::fortress::NPC_MENU_BIT_PULLEY) != 0 {
                            menu.gate_state = fortresses.gate_state(target_pos);
                        }
                        let result =
                            TargetEntityResult::success_standard_npc_with_menu(target.unique_id, menu).with_fortress_tax(tax);
                        client.send(TargetEntityResponse::new(result));
                        ClientWindows::dialogue_shown(&mut cmd, entity);
                    },
                    (_, _, _, Some(_)) if target_entity != entity => {
                        // 1.696 blocks subsequent NPC clicks until B045 clears its pending selection.
                        client.send(TargetEntityResponse::new(TargetEntityResult::success_player(target.unique_id)));
                    },
                    _ => {
                        client.send(TargetEntityResponse::new(TargetEntityResult::failure(
                            TargetEntityError::InvalidTarget,
                        )));
                        continue;
                    },
                }
                cmd.entity(entity).try_insert(Target(target_entity));
            } else {
                client.send(TargetEntityResponse::new(TargetEntityResult::failure(
                    TargetEntityError::InvalidTarget,
                )));
            };
        } else {
            client.send(TargetEntityResponse::new(TargetEntityResult::failure(
                TargetEntityError::InvalidTarget,
            )));
        }
    }

    for event in reader_untarget.read() {
        let Ok((entity, client, _, current_target, _, chest, shopping, _)) = query.get_mut(event.player) else {
            continue;
        };

        // The player closed the tomb before its answer came. A click of this same batch may be the
        // newer request, because the client closes the old window first. It stays.
        let uid = event.input.unique_id;
        if !just_clicked.contains(&entity) && tomb.waits_for(entity).is_some_and(|waiting| uid == 0 || uid == waiting) {
            tomb.take(entity);
            crate::game::instance::refuse(client);
        }

        // 0x0087EA60 sends either the selected UID or zero.
        // Acknowledge 0x704B whenever unique_id == 0 or the target entity still exists in the world,
        // while avoiding unsolicited/stale 0xB04B after a monster despawns.
        let can_ack_untarget = event.input.unique_id == 0
            || lookup
                .get_entity_for_id(event.input.unique_id)
                .is_some_and(|req_entity| target_lookup.get(req_entity).is_ok())
            || current_target.is_some_and(|target| target_lookup.get(target.0).is_ok());

        if can_ack_untarget {
            if let Ok(mut session) = conversations.get_mut(entity) {
                session.close_conversation(time.elapsed());
            }
            if let Some(mut chest) = chest {
                chest.set_open_npc(None);
            }
            let uid = event.input.unique_id;
            let merchant = current_target.map(|t| t.0).filter(|&id| !shopping
                && (uid == 0 || lookup.get_entity_for_id(uid) == Some(id))
                && matches!(target_lookup.get(id), Ok((_, _, _, Some(npc), ..)) if npc.menu == NpcMenu::Shop
                    || has_option(npc.option_mask, NPC_OPTION_STORAGE)));
            let paired = merchant.is_some_and(|id| opening.iter().any(|&(who, shop)|
                who == entity && lookup.get_entity_for_id(shop) == Some(id)));
            tracing::info!(uid = event.input.unique_id, paired, "704B NPC close");
            cmd.entity(entity).try_remove::<(OpenShop, ShopTransition)>();
            if !paired {
                cmd.entity(entity).try_remove::<Target>();
                if let Some(id) = merchant.filter(|_| uid != 0) {
                    cmd.entity(entity).try_insert(ShopTransition(id, time.elapsed()));
                }
                client.send(UnTargetEntityResponse::new(true));
                ClientWindows::closed(&mut cmd, entity);
            }
        }
    }
}

fn has_option(mask: u64, option: u8) -> bool {
    mask & 1u64.checked_shl(option.into()).unwrap_or_default() != 0
}

pub(crate) fn open_npc_shop(
    time: Res<Time<Real>>,
    mut requests: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    mut players: Query<(
        &Client,
        &Position,
        &Player,
        &Health,
        Option<&Target>,
        Option<&mut AccountChest>,
        Option<&QuestSession>,
        Option<&ShopTransition>,
        super::jobs::Dress,
    )>,
    npcs: Query<(&Position, &NPC, Option<&GameEntity>)>,
    settings: Option<Res<crate::config::GameConfig>>,
    lookup: Res<EntityLookup>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, position, player, health, target, mut chest, quests, transition, dress)) = players.get_mut(event.player) else {
            continue;
        };
        cmd.entity(event.player).try_remove::<(OpenShop, ShopTransition)>();
        let option = event.input.option;
        if let Some(chest) = chest.as_mut() {
            chest.set_open_npc(None);
        }
        if option == NPC_OPTION_TALK_END {
            cmd.entity(event.player).try_remove::<Target>();
            client.send(UnTargetEntityResponse::new(true));
            ClientWindows::closed(&mut cmd, event.player);
            continue;
        }
        // Never acknowledge an action from a stale or unrelated NPC menu.
        let Some(entity) = lookup
            .get_entity_for_id(event.input.unique_id)
            .filter(|&id| target.map_or_else(
                || transfers_menu(option) && transition.is_some_and(|t| t.permits(id, time.elapsed())),
                |t| t.entity() == id,
            ))
        else {
            tracing::warn!(uid = event.input.unique_id, option, selected = ?target.map(|t| t.0), "B046 stale selection");
            client.send(NpcTalkResponse::Failure { error: 0 });
            continue;
        };
        let Ok((npc_pos, npc, model)) = npcs.get(entity) else {
            client.send(NpcTalkResponse::Failure { error: 0 });
            continue;
        };
        if player.character.state != silkroad_game_base::SpawningState::Finished
            || health.is_dead()
            || npc_pos.gap_to(position) >= MAX_TARGET_DISTANCE
            || !has_option(service_mask(npc.option_mask, model, model.and_then(|m| dress.shop_side(m.ref_id)), settings.as_deref()), option)
            || (option == silkroad_protocol::world::NPC_OPTION_TALK_START && quests.is_none_or(QuestSession::busy))
            || (option == NPC_SHOP_OPTION && npc.menu != NpcMenu::Shop)
        {
            tracing::warn!(uid = event.input.unique_id, option, menu = ?npc.menu, mask = npc.option_mask,
                joined = player.character.state == silkroad_game_base::SpawningState::Finished,
                dead = health.is_dead(), meters = npc_pos.gap_to(position).sqrt()/10.,
                "B046 rejected menu option");
            client.send(NpcTalkResponse::Failure { error: 0 });
            continue;
        }
        tracing::info!(player = ?event.player, unique_id = event.input.unique_id, option, "Handling NpcTalkRequest");
        if option == NPC_OPTION_STORAGE {
            if let Some(mut chest) = chest {
                cmd.entity(event.player).try_insert(Target(entity));
                on_npc_storage_talk(client, &mut chest, entity);
                ClientWindows::trade_shown(&mut cmd, event.player);
            } else {
                client.send(NpcTalkResponse::Failure { error: 0 });
            }
        } else if option == silkroad_protocol::world::NPC_OPTION_WITHDRAW_SKILL {
            cmd.entity(event.player).try_insert(super::withdrawal::WindowWanted);
        } else {
            if option == NPC_SHOP_OPTION {
                cmd.entity(event.player).try_insert((Target(entity), OpenShop(entity)));
                ClientWindows::trade_shown(&mut cmd, event.player);
            }
            client.send(NpcTalkResponse::Success { option });
            if option == NPC_SHOP_OPTION {
                if let (Some(model), Some(config)) = (model, settings.as_deref().filter(|c| c.systems.companions)) {
                    let shop = super::jobs::merchants::catalog(model.ref_id, dress.shop_side(model.ref_id), config.systems.job_robbery);
                    if let Some(quotes) = super::companions::specialty_quotes(shop) {
                        client.send(quotes);
                    }
                }
            }
        }
    }
}

#[test]
fn merchant_window_transition_is_short_and_npc_specific() {
    assert!(transfers_menu(NPC_SHOP_OPTION));
    assert!(transfers_menu(silkroad_protocol::world::NPC_OPTION_WITHDRAW_SKILL));
    assert!(transfers_menu(NPC_MENU_BIT_AVATAR_MAGIC));
    assert!(!has_option(1 << NPC_SHOP_OPTION, NPC_MENU_BIT_AVATAR_MAGIC));
    assert!(has_option(1 << 30, NPC_MENU_BIT_AVATAR_MAGIC));
    assert!(transfers_menu(3));
    assert!(has_option(13, NPC_OPTION_STORAGE));
    assert!(!transfers_menu(NPC_OPTION_TALK_END));
    use std::time::Duration;
    let a = Entity::from_raw_u32(20).unwrap();
    let b = Entity::from_raw_u32(21).unwrap();
    let menu = ShopTransition(a, Duration::from_secs(1));
    assert!(menu.permits(a, Duration::from_millis(1002)));
    assert!(!menu.permits(b, Duration::from_millis(1002)));
    assert!(!menu.permits(a, Duration::from_millis(1350)));
    assert!(!menu.permits(a, Duration::ZERO));
}

#[test]
fn premium_services_only_accept_visible_choices() {
    use silkroad_protocol::renaming::*;
    let mut config = crate::config::GameConfig::default();
    let all = 5 | NPC_MENU_MASK;
    config.systems.renaming = false;
    assert_eq!(service_mask(all, None, None, Some(&config)), 5);
    config.systems.renaming = true;
    config.systems.jobs = false;
    assert_eq!(service_mask(all, None, None, Some(&config)), all & !(1 << NPC_MENU_BIT_JOB_ALIAS));
    config.systems.jobs = true;
    assert_eq!(service_mask(all, None, None, Some(&config)), all);
}

#[test]
fn npc_menu_requires_the_exact_advertised_option() {
    assert!(has_option(0x2005, 13));
    assert!(!has_option(0x2005, NPC_SHOP_OPTION));
    assert!(has_option(1 << 62, 62));
    assert!(!has_option(u64::MAX, 64));
    assert!(!has_option(u64::MAX, 255));
}

pub(crate) fn deselect_despawned(
    query: Query<(Entity, &Target)>,
    target_query: Query<()>,
    sight: super::stealth::Sight,
    mut cmd: Commands,
) {
    for (entity, target) in &query {
        if target_query.get(target.0).is_err() || !sight.can_see(entity, target.0) {
            cmd.entity(entity).remove::<(Target, OpenShop)>();
        }
    }
}

#[test]
fn selecting_another_player_replies_before_the_next_npc_click() {
    use silkroad_definitions::Region;
    use silkroad_game_base::{Heading, LocalPosition};
    use skrillax_server::Connection;

    let mut app = App::new();
    app.init_resource::<Time<Real>>()
        .init_resource::<EntityLookup>()
        .init_resource::<crate::config::GameConfig>()
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<PlayerInputEvent<TargetEntity>>()
        .add_message::<PlayerInputEvent<UnTargetEntity>>()
        .add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_systems(Update, player_update_target);
    let pos = || Position::new(
        LocalPosition(Region::from(25000), cgmath::Vector3::new(100., 0., 100.)).to_global(),
        Heading::from(0u16),
    );
    let (connection, peer) = Connection::detached();
    let me = app.world_mut().spawn((Client(connection), pos(), Leveled::new(50, 50))).id();
    let other = app.world_mut().spawn((Player::for_test("other"), pos(), Health::new(100))).id();
    let npc = NPC { raw_heading: 0, menu: NpcMenu::Standard, option_mask: 5, travel: None };
    let merchant = app.world_mut().spawn((npc, pos())).id();
    let mut lookup = app.world_mut().resource_mut::<EntityLookup>();
    lookup.add_entity(778, other);
    lookup.add_entity(200, merchant);

    for (uid, expected) in [(200, merchant), (778, other), (778, other), (200, merchant)] {
        app.world_mut().write_message(PlayerInputEvent::new(me, TargetEntity { unique_id: uid }));
        app.update();
        let packet = peer.sent().expect("each selection must release the client");
        let reply = packet.as_packet::<TargetEntityResponse>().unwrap();
        let TargetEntityResult::Success(data) = &reply.result else { panic!("selection rejected") };
        assert_eq!(data.standard_npc_menu().map(|m| m.option_mask), (uid == 200).then_some(5));
        assert_eq!(app.world().get::<Target>(me).unwrap().entity(), expected);
        assert!(peer.sent().is_none());
    }
}
