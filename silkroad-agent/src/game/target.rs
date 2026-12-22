use crate::comp::exp::Leveled;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::ext::Navmesh;
use crate::game::chest::{on_npc_storage_talk, AccountChest};
use crate::game::quest::QuestSession;
use crate::game::recovery::{available_return_point, has_city_route, ReturnGate};
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use cgmath::MetricSpace;
use derive_more::Deref;
use silkroad_protocol::world::{
    NpcTalkRequest, NpcTalkResponse, TargetEntity, TargetEntityError, TargetEntityResponse, TargetEntityResult,
    UnTargetEntity, UnTargetEntityResponse, GATE_MENU_BIT_RETURN_POINT, GATE_MENU_BIT_TRAVEL, NPC_OPTION_STORAGE,
    NPC_OPTION_TALK_END, NPC_SHOP_OPTION,
};

pub(crate) const MAX_TARGET_DISTANCE: f32 = 500. * 500.;

#[derive(Component, Deref)]
#[component(storage = "SparseSet")]
pub(crate) struct Target(Entity);

/// Present only while a validated NPC shop dialogue is open.
#[derive(Component)]
pub(crate) struct OpenShop(pub Entity);

impl Target {
    pub fn entity(&self) -> Entity {
        self.0
    }
}

pub(crate) fn player_update_target(
    mut query: Query<(
        Entity,
        &Client,
        &Position,
        Option<&Target>,
        &Leveled,
        Option<&mut AccountChest>,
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
    )>,
    mut conversations: Query<&mut QuestSession>,
    mut reader_target: MessageReader<PlayerInputEvent<TargetEntity>>,
    mut reader_untarget: MessageReader<PlayerInputEvent<UnTargetEntity>>,
) {
    for event in reader_target.read() {
        let Ok((entity, client, pos, _, level, chest)) = query.get_mut(event.player) else {
            continue;
        };

        if let Ok(mut session) = conversations.get_mut(entity) {
            session.end_conversation();
        }
        if let Some(mut chest) = chest {
            chest.set_open_npc(None);
        }
        cmd.entity(entity).try_remove::<OpenShop>();
        let target = &event.input;
        tracing::info!(player = ?entity, target = target.unique_id, "7045 selection");
        if let Some(target_entity) = lookup.get_entity_for_id(target.unique_id) {
            if let Ok((target_pos, health, monster, npc, player, gate)) = target_lookup.get(target_entity) {
                let distance = target_pos.position().distance2(pos.position().0);
                tracing::info!(meters = distance.sqrt() / 10., mob = monster.is_some(), hp = ?health.map(|h| h.current_health), "target lookup");
                if distance >= MAX_TARGET_DISTANCE {
                    // Is this an adequate response?
                    client.send(TargetEntityResponse::new(TargetEntityResult::failure(
                        TargetEntityError::InvalidTarget,
                    )));
                    continue;
                }

                if let Some(gate) = gate {
                    let mut menu = 1u64 << silkroad_protocol::world::NPC_MENU_BIT_TALK_END;
                    if available_return_point(gate.teleport_id, &navmesh).is_some() {
                        menu |= 1u64 << GATE_MENU_BIT_RETURN_POINT;
                    }
                    if has_city_route(
                        gate.teleport_id,
                        level.current_level(),
                        settings.max_level,
                        &navmesh,
                        &settings.disabled_regions,
                    ) {
                        menu |= 1u64 << GATE_MENU_BIT_TRAVEL;
                    }
                    client.send(TargetEntityResponse::new(TargetEntityResult::success_teleport_gate(
                        target.unique_id,
                        menu,
                        gate.has_tax.then_some(0),
                    )));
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
                        let result = match npc.menu {
                            NpcMenu::Special => TargetEntityResult::success_npc(target.unique_id),
                            NpcMenu::Standard | NpcMenu::Shop => {
                                TargetEntityResult::success_standard_npc_with_mask(target.unique_id, npc.option_mask)
                            },
                        };
                        client.send(TargetEntityResponse::new(result));
                    },
                    (Some(health), _, _, Some(player)) => {},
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
        let Ok((entity, client, _, current_target, _, chest)) = query.get_mut(event.player) else {
            continue;
        };

        // 0x0087EA60 (called by CIFStore::OnCloseWnd and "End conversation.") sends 0x704B
        // with unique_id = [0x19f41f4 + 0x5c8] (which is 0 for 0xB045 NPC interactions).
        // Acknowledge 0x704B whenever unique_id == 0 or the target entity still exists in the world,
        // while avoiding unsolicited/stale 0xB04B after a monster despawns.
        let can_ack_untarget = event.input.unique_id == 0
            || lookup
                .get_entity_for_id(event.input.unique_id)
                .is_some_and(|req_entity| target_lookup.get(req_entity).is_ok())
            || current_target.is_some_and(|target| target_lookup.get(target.0).is_ok());

        if can_ack_untarget {
            if let Ok(mut session) = conversations.get_mut(entity) {
                session.end_conversation();
            }
            if let Some(mut chest) = chest {
                chest.set_open_npc(None);
            }
            cmd.entity(entity).remove::<(Target, OpenShop)>();
            client.send(UnTargetEntityResponse::new(true));
        }
    }
}

fn has_option(mask: u64, option: u8) -> bool {
    mask & 1u64.checked_shl(option.into()).unwrap_or_default() != 0
}

pub(crate) fn open_npc_shop(
    mut requests: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    mut players: Query<(
        &Client,
        &Position,
        &Player,
        &Health,
        Option<&Target>,
        Option<&mut AccountChest>,
        Option<&QuestSession>,
    )>,
    npcs: Query<(&Position, &NPC)>,
    lookup: Res<EntityLookup>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, position, player, health, target, mut chest, quests)) = players.get_mut(event.player) else {
            continue;
        };
        cmd.entity(event.player).try_remove::<OpenShop>();
        let option = event.input.option;
        if let Some(chest) = chest.as_mut() {
            chest.set_open_npc(None);
        }
        if option == NPC_OPTION_TALK_END {
            cmd.entity(event.player).try_remove::<Target>();
            client.send(UnTargetEntityResponse::new(true));
            continue;
        }
        // Never acknowledge an action from a stale or unrelated NPC menu.
        let Some(entity) = lookup
            .get_entity_for_id(event.input.unique_id)
            .filter(|&id| target.is_some_and(|t| t.entity() == id))
        else {
            client.send(NpcTalkResponse::Failure { error: 0 });
            continue;
        };
        let Ok((npc_pos, npc)) = npcs.get(entity) else {
            client.send(NpcTalkResponse::Failure { error: 0 });
            continue;
        };
        if player.character.state != silkroad_game_base::SpawningState::Finished
            || health.is_dead()
            || npc_pos.position().distance2(position.position().0) >= MAX_TARGET_DISTANCE
            || !has_option(npc.option_mask, option)
            || (option == silkroad_protocol::world::NPC_OPTION_TALK_START && quests.is_none_or(QuestSession::busy))
            || (option == NPC_SHOP_OPTION && npc.menu != NpcMenu::Shop)
        {
            client.send(NpcTalkResponse::Failure { error: 0 });
            continue;
        }
        tracing::info!(player = ?event.player, unique_id = event.input.unique_id, option, "Handling NpcTalkRequest");
        if option == NPC_OPTION_STORAGE {
            if let Some(mut chest) = chest {
                on_npc_storage_talk(client, &mut chest, entity);
            } else {
                client.send(NpcTalkResponse::Failure { error: 0 });
            }
        } else {
            if option == NPC_SHOP_OPTION {
                cmd.entity(event.player).try_insert(OpenShop(entity));
            }
            client.send(NpcTalkResponse::Success { option });
        }
    }
}

#[test]
fn npc_menu_requires_the_exact_advertised_option() {
    assert!(has_option(0x2005, 13));
    assert!(!has_option(0x2005, NPC_SHOP_OPTION));
    assert!(has_option(1 << 62, 62));
    assert!(!has_option(u64::MAX, 64));
    assert!(!has_option(u64::MAX, 255));
}

pub(crate) fn deselect_despawned(query: Query<(Entity, &Target)>, target_query: Query<()>, mut cmd: Commands) {
    for (entity, target) in &query {
        if target_query.get(target.0).is_err() {
            cmd.entity(entity).remove::<(Target, OpenShop)>();
        }
    }
}
