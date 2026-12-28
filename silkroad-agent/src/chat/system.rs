use crate::cmd::{CommandExecutionExt, Sender};
use crate::comp::damage::Invincible;
use crate::comp::monster::SpawnedBy;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::{Invisible, Visibility};
use crate::comp::GameEntity;
use crate::event::SpawnMonster;
use crate::game::block_list::BlockList;
use crate::game::drop::SpawnDrop;
use crate::game::party::Parties;
use crate::input::PlayerInputEvent;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use silkroad_definitions::type_id::{
    ObjectConsumable, ObjectConsumableCurrency, ObjectEntity, ObjectItem, ObjectNonPlayer, ObjectType,
};
use silkroad_game_base::{Item, ItemTypeData};
use silkroad_protocol::block_list::BlockKind;
use silkroad_protocol::chat::{
    ChatErrorCode, ChatMessage, ChatMessageResponse, ChatMessageResult, ChatSource, ChatTarget, ChatUpdate,
};
use silkroad_protocol::gm::{GmCommand, GmResponse};
use std::time::Duration;
use tracing::{debug, info};
use super::limits::{chat_line, Throttle};

/// Shared by all channels: a burst of six lines, then one per second.
pub(crate) struct ChatRate(Throttle);

impl Default for ChatRate {
    fn default() -> Self {
        ChatRate(Throttle::new(6, Duration::from_secs(1)))
    }
}

fn is_command(message: &ChatMessage, player: &Player) -> bool {
    message.message.starts_with('.')
        && match message.target {
            ChatTarget::All => player.user.permissions.is_developer(),
            ChatTarget::AllGm => player.user.permissions.can_open_console(),
            _ => false,
        }
}

fn can_send_message(message: &ChatMessage, player: &Player) -> bool {
    match message.target {
        ChatTarget::AllGm => player.user.permissions.can_open_console(),
        ChatTarget::NPC | ChatTarget::Notice | ChatTarget::Global => false,
        _ => true,
    }
}

pub(crate) fn handle_chat(
    mut query: Query<(Entity, &Client, &GameEntity, &Visibility, &Player, Has<crate::game::jobs::Career>, crate::game::jobs::Dress)>,
    lookup: Res<EntityLookup>,
    others: Query<(&Client, &Player)>,
    sight: crate::game::stealth::Sight,
    blocks: Query<&BlockList>,
    mut cmds: Commands,
    mut reader: MessageReader<PlayerInputEvent<ChatMessage>>,
    guilds: Res<super::guild::Directory>,
    parties: Res<Parties>,
    stalls: Option<Res<crate::game::stall::Stalls>>,
    mut links: Option<ResMut<super::links::ItemLinks>>,
    channels: super::channels::Channels,
    time: Res<Time>,
    mut rate: Local<ChatRate>,
) {
    for event in reader.read() {
        let Ok((entity, client, game_entity, visibility, player, has_job_data, dress)) = query.get_mut(event.player) else {
            continue;
        };

        let message = &event.input;

        debug!(identifier = ?client.id(), "Received chat message: {} @ {}", message.message, message.index);
        // Staff commands are not chat. The packet budget still bounds them.
        let mut linked = None;
        let text = if is_command(message, player) {
            Some(message.message.clone())
        } else {
            let claimed = links.as_mut().and_then(|links| links.claim(entity, message));
            let line = match claimed {
                Some((line, items)) => {
                    linked = Some(items);
                    Some(line)
                },
                None => chat_line(&message.message),
            };
            line
                .filter(|_| can_send_message(message, player) && rate.0.allow(player.user.id, time.elapsed()))
        };
        let Some(text) = text else {
            super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                ChatMessageResult::error(ChatErrorCode::InvalidTarget),
                message.target,
                message.index,
            ));
            continue;
        };

        // The writer sees the own line too and needs the same items for it.
        if let Some(items) = &linked {
            items.send(client);
        }
        let say = |to: &Client, update: ChatUpdate| {
            if let Some(items) = &linked {
                items.send(to);
            }
            if let Some(channel)=super::web::channel(message.target){
                super::web::record(to,channel,&player.character.name,"",&update.message);
            }
            to.send(update);
        };

        match message.target {
            ChatTarget::Guild => {
                let result=if let Some((id,_))=guilds.0.get(&entity) {
                    let update=ChatUpdate::new(ChatSource::guild(player.character.name.clone()),text.clone());
                    for (other,(guild,_)) in &guilds.0 {
                        if other!=&entity && guild==id {
                            if let Ok((recipient,_))=others.get(*other){say(recipient, update.clone());}
                        }
                    }
                    ChatMessageResult::Success
                } else {ChatMessageResult::error(ChatErrorCode::InvalidTarget)};
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(result,message.target,message.index));
            },
            ChatTarget::All => {
                // Local compatibility for old cart inventory. Never broadcast
                // this preference or pass it into the staff command parser.
                if matches!(text.as_str(), ".jobshops on" | ".jobshops off") {
                    let enabled = text == ".jobshops on";
                    let reply = if !has_job_data {
                        "Job shops are unavailable."
                    } else {
                        cmds.entity(entity).try_insert(crate::game::jobs::ShopMode(enabled));
                        if enabled {
                            "Legacy cargo shops enabled until logout. Reopen the merchant. Use .jobshops off to restore town NPCs."
                        } else {
                            "Town NPCs restored. Reopen the merchant."
                        }
                    };
                    super::web::response(client,&player.character.name,message,ChatMessageResponse::new(ChatMessageResult::Success, message.target, message.index));
                    client.send(ChatUpdate::new(ChatSource::Notice, reply.to_owned()));
                    continue;
                }
                if player.user.permissions.is_developer() && message.message.starts_with('.') {
                    let message_without_dot = message.message.trim_start_matches('.');
                    cmds.enqueue_chat_command(Sender::Player(entity), message_without_dot.to_string());
                    continue;
                }

                visibility
                    .entities_in_radius
                    .iter()
                    .filter(|listener| sight.can_see(listener.0, entity))
                    .filter_map(|entity| others.get(entity.0).ok())
                    .for_each(|(client, _)| {
                        say(client, ChatUpdate::new(
                            ChatSource::all(game_entity.unique_id),
                            text.clone(),
                        ));
                    });
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                    ChatMessageResult::Success,
                    message.target,
                    message.index,
                ));
            },
            ChatTarget::AllGm => {
                if message.message.starts_with('.') {
                    let message_without_dot = message.message.trim_start_matches('.');
                    cmds.enqueue_chat_command(Sender::Player(entity), message_without_dot.to_string());
                    continue;
                }

                others
                    .iter()
                    .filter(|(_, player)| player.user.permissions.can_open_console())
                    .filter(|(_, other)| other.user.id != player.user.id)
                    .for_each(|(client, _)| {
                        say(client, ChatUpdate::new(
                            ChatSource::allgm(game_entity.unique_id),
                            text.clone(),
                        ));
                    });
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                    ChatMessageResult::Success,
                    message.target,
                    message.index,
                ));
            },
            ChatTarget::PrivateMessage if dress.side().is_some() => {
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                    ChatMessageResult::error(ChatErrorCode::WhisperMuted),
                    message.target,
                    message.index,
                ));
                client.send(ChatUpdate::new(ChatSource::Notice, "Cannot whisper under job status.".to_owned()));
            },
            ChatTarget::PrivateMessage => {
                let recipient = message.recipient.as_ref().and_then(|target| lookup.get_entity_for_name(target));
                match recipient.and_then(|entity| others.get(entity).ok()) {
                    Some(_) if recipient
                        .and_then(|entity| blocks.get(entity).ok())
                        .is_some_and(|lists| lists.blocks(BlockKind::Whisper, player.character.id)) =>
                    {
                        super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                            ChatMessageResult::error(ChatErrorCode::WhisperMuted),
                            message.target,
                            message.index,
                        ));
                    },
                    Some((other, _)) => {
                        say(other, ChatUpdate::new(
                            ChatSource::privatemessage(player.character.name.clone()),
                            text.clone(),
                        ));
                        super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                            ChatMessageResult::Success,
                            message.target,
                            message.index,
                        ));
                    },
                    None => {
                        super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                            ChatMessageResult::error(ChatErrorCode::InvalidTarget),
                            message.target,
                            message.index,
                        ));
                    },
                }
            },
            ChatTarget::Party => {
                let result = if let Some(members) = parties.members(entity) {
                    let update = ChatUpdate::new(ChatSource::party(player.character.name.clone()), text.clone());
                    for (target, _) in members.iter().filter(|&&member| member != entity).filter_map(|&member| others.get(member).ok()) {
                        say(target, update.clone());
                    }
                    ChatMessageResult::Success
                } else {
                    ChatMessageResult::error(ChatErrorCode::InvalidTarget)
                };
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(result, message.target, message.index));
            },
            ChatTarget::Stall => {
                let result = if let Some(inside) = stalls.as_ref().and_then(|stalls| stalls.others_inside(entity)) {
                    let update = ChatUpdate::new(ChatSource::stall(player.character.name.clone()), text.clone());
                    for (target, _) in inside.iter().filter_map(|&other| others.get(other).ok()) {
                        say(target, update.clone());
                    }
                    ChatMessageResult::Success
                } else {
                    ChatMessageResult::error(ChatErrorCode::InvalidTarget)
                };
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(result, message.target, message.index));
            },
            ChatTarget::Union => {
                let result = match channels.allies(&guilds, entity, player.character.id, &text) {
                    Ok((readers, line)) => {
                        let update = ChatUpdate::new(ChatSource::union(player.character.name.clone()), line);
                        for (target, _) in readers.iter().filter_map(|&reader| others.get(reader).ok()) {
                            say(target, update.clone());
                        }
                        ChatMessageResult::Success
                    },
                    Err(code) => ChatMessageResult::error(code),
                };
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(result, message.target, message.index));
            },
            ChatTarget::Academy => {
                let result = if let Some(members) = channels.academy(player.character.id) {
                    let update = ChatUpdate::new(ChatSource::academy(player.character.name.clone()), text.clone());
                    for (target, other) in &others {
                        if other.character.id != player.character.id && members.contains(&other.character.id) {
                            say(target, update.clone());
                        }
                    }
                    ChatMessageResult::Success
                } else {
                    ChatMessageResult::error(ChatErrorCode::InvalidTarget)
                };
                super::web::response(client,&player.character.name,message,ChatMessageResponse::new(result, message.target, message.index));
            },
            // No other channel exists yet. The writer must still get an answer.
            _ => super::web::response(client,&player.character.name,message,ChatMessageResponse::new(
                ChatMessageResult::error(ChatErrorCode::InvalidTarget),
                message.target,
                message.index,
            )),
        }
    }
}

pub(crate) fn handle_gm_commands(
    query: Query<(Entity, &Client, &Position, &Player, Option<&Invincible>, Option<&Invisible>)>,
    mut commands: Commands,
    mut item_spawn: MessageWriter<SpawnDrop>,
    mut monster_spawn: MessageWriter<SpawnMonster>,
    mut reader: MessageReader<PlayerInputEvent<GmCommand>>,
    selected: Query<(&crate::game::target::Target, &Visibility)>,
    mobs: Query<&SpawnedBy, With<crate::comp::monster::Monster>>,
    blocked: Query<(),Or<(With<crate::agent::state::Dead>,With<crate::game::recovery::Recovery>,With<crate::game::jobs::Career>)>>,
    pets: Query<&crate::game::companions::PetKeeper>,
    lookup: Option<Res<EntityLookup>>,
    nav: Option<Res<crate::ext::Navmesh>>,
    settings: Option<Res<crate::config::GameConfig>>,
    time: Res<Time>,
    mut limit: Local<Option<Throttle>>,
    mut journal: crate::cmd::history::Journal,
    mut orders: MessageWriter<super::staff::Order>,
) {
    for event in reader.read() {
        let Ok((entity, client, position, player, invincible, invisible)) = query.get(event.player) else {
            continue;
        };
        let command_id = event.input.command_id();
        let action = match &event.input {
            GmCommand::Ping => "Ping",
            GmCommand::WorldStatus => "World status",
            GmCommand::FindUser { .. } => "Find player",
            GmCommand::MoveToUser { .. } => "Move to player",
            GmCommand::GoTown => "Return to town",
            GmCommand::KillMonster { .. } => "Remove summon",
            GmCommand::SpawnMonster { .. } => "Spawn monster",
            GmCommand::MakeItem { .. } => "Make item",
            GmCommand::Invisible => "Invisibility",
            GmCommand::Invincible => "Invincibility",
            GmCommand::Kick { .. } => "Disconnect player",
            GmCommand::ToTown { .. } => "Send to town",
            GmCommand::Stat { .. } => "Player state",
            GmCommand::MoveTo { .. } => "Move to place",
            GmCommand::Summon { .. } => "Summon player",
            GmCommand::SummonGuild { .. } => "Summon guild",
            GmCommand::MoveToNpc { .. } => "Move to NPC",
            GmCommand::Unsupported { .. } => "Unsupported command",
        };
        let mut audit = |result, target: &str, review| journal.record(entity, action, result, target, review);
        if !matches!(command_id, 1..=8 | 13..=18 | 20 | 31 | 72) || !player.user.permissions.can_execute(command_id as i16) {
            audit("Rejected", &format!("Command #{command_id}"), true);
            warn!(user_id = player.user.id, command_id, "Rejected GM command: unauthorized or unsupported");
            client.send(GmResponse::success_message(format!(
                "Command {} not authorized or not supported.",
                command_id
            )));
            continue;
        }
        if !limit.get_or_insert_with(||Throttle::new(6,Duration::from_secs(1))).allow(player.user.id,time.elapsed()) {
            audit("Rate limited", "", false);
            client.send(GmResponse::success_message("Slow down.".into()));
            continue;
        }
        info!(user_id = player.user.id, command_id, "Authorized staff command");

        match &event.input {
            GmCommand::Ping => {
                audit("OK", "", false);
                client.send(GmResponse::success_message("Pong".into()));
            }
            GmCommand::WorldStatus => {
                audit("OK", "", false);
                client.send(GmResponse::success_message(format!("{} players in world", query.iter().count())));
            }
            GmCommand::FindUser { .. } | GmCommand::MoveToUser { .. } | GmCommand::GoTown => {
                let target = match &event.input {
                    GmCommand::FindUser { name } | GmCommand::MoveToUser { name } => name.as_str(),
                    _ => "",
                };
                let destination = match &event.input {
                    GmCommand::GoTown => nav.as_ref().and_then(|mesh| crate::game::recovery::player_return_point(
                        player.character.race, player.return_teleport_id, mesh,
                    )).map(|p|p.position()),
                    GmCommand::FindUser { name } | GmCommand::MoveToUser { name } => {
                        lookup.as_ref().and_then(|l| l.get_entity_for_name(name))
                            .and_then(|other|query.get(other).ok()).map(|(_,_,p,_,_,_)| p.position())
                    },
                    _ => None,
                };
                let Some(dest) = destination else {
                    audit("Unavailable", "", false);
                    client.send(GmResponse::success_message("Destination unavailable.".into()));
                    continue;
                };
                let local = dest.to_local();
                if matches!(&event.input,GmCommand::FindUser{..}) {
                    audit("OK", target, false);
                    client.send(GmResponse::success_message(format!("Region {} local X {:.1} Y {:.1} Z {:.1}",
                        local.0.id(),local.1.x,local.1.z,local.1.y)));
                    continue;
                }
                if position.location().region().is_dungeon() || local.0.is_dungeon() ||
                    settings.as_ref().is_none_or(|s|s.disabled_regions.contains(&local.0.id())) ||
                    blocked.get(entity).is_ok() || pets.get(entity).is_ok_and(|k|k.has_cargo()) {
                    audit("Blocked", target, false);
                    client.send(GmResponse::success_message("Cannot move from here or with cargo.".into()));
                    continue;
                }
                commands.entity(entity).queue(move |mut e: EntityWorldMut| {
                    if let Some(mut pos)=e.get_mut::<Position>() { pos.move_to(dest); }
                });
                audit("Queued", target, false);
                client.send(GmResponse::success_message("Moving.".into()));
            },
            GmCommand::KillMonster { unique_id, unknown } => {
                let target = selected.get(entity).ok().and_then(|(target,view)| {
                    view.entities_in_radius.iter().find(|r|r.0==target.entity() && r.1.unique_id==*unique_id)
                }).map(|r|r.0);
                if let Some(mob) = target.filter(|_| *unknown<=100 || *unknown==255)
                    .filter(|t| matches!(mobs.get(*t),Ok(SpawnedBy::Player(owner) | SpawnedBy::Test(owner)) if *owner==entity)) {
                    commands.entity(mob).try_insert(crate::comp::Despawn::despawn_after_seconds(0));
                    audit("Queued", &format!("Monster instance #{unique_id}"), false);
                    client.send(GmResponse::success_message("Removed summoned monster without rewards.".into()));
                } else {
                    audit("Rejected", &format!("Monster instance #{unique_id}"), false);
                    client.send(GmResponse::success_message("Select your own visible test monster.".into()));
                }
            },
            GmCommand::SpawnMonster { ref_id, amount, rarity } => {
                let valid = WorldData::characters().find_id(*ref_id).is_some_and(|entry| {
                    entry.common.service
                        && matches!(ObjectType::from_type_id(&entry.common.type_id),
                            Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(_)))))
                        && (u8::from(*rarity) == 0
                            || *rarity == entry.rarity
                            || (u8::from(entry.rarity) == 0 && matches!(u8::from(*rarity), 1 | 4 | 6 | 0x10 | 0x11 | 0x14 | 0x16)))
                });
                if !valid || !(1..=32).contains(amount) {
                    audit("Rejected", &format!("{amount} × monster #{ref_id}"), true);
                    warn!(user_id = player.user.id, ref_id, amount, "SpawnMonster rejected: invalid monster ID or count");
                    client.send(GmResponse::success_message(format!(
                        "Invalid monster ref_id {} or amount {} (must be 1..=32)",
                        ref_id, amount
                    )));
                    continue;
                }
                let name = WorldData::characters().find_id(*ref_id)
                    .map(|m| crate::management::admin::catalogue::label(&m.common.id).to_owned()).unwrap_or_else(|| "Monster".into());
                audit("Queued", &format!("{amount} × {name} (#{ref_id}, rarity {})", u8::from(*rarity)), *amount >= 10);
                let origin = if WorldData::characters().find_id(*ref_id).is_some_and(|entry| {
                    crate::game::spawn::is_rusty_rat(*ref_id, &entry.common.id)
                }) {
                    SpawnedBy::Test(entity)
                } else {
                    SpawnedBy::Player(entity)
                };
                for _ in 0..*amount {
                    monster_spawn.write(SpawnMonster {
                        ref_id: *ref_id,
                        location: position.location(),
                        beside: Some(*position),
                        spawner: Some(origin),
                        rarity: (u8::from(*rarity) != 0).then_some(*rarity),
                    });
                }
                client.send(GmResponse::success_message(format!(
                    "Spawned {} of {}",
                    *amount, ref_id
                )));
            },
            GmCommand::MakeItem { ref_id, upgrade } => {
                let Some(item) = WorldData::items().find_id(*ref_id).filter(|item| item.common.service) else {
                    audit("Rejected", &format!("Item #{ref_id}"), true);
                    warn!(user_id = player.user.id, ref_id, "MakeItem rejected: item not found or disabled");
                    client.send(GmResponse::success_message(format!(
                        "Invalid item ref_id {}",
                        ref_id
                    )));
                    continue;
                };
                let object_type = ObjectType::from_type_id(&item.common.type_id);
                if !item.allows_ground_loot() {
                    audit("Rejected", &format!("Item #{ref_id}"), true);
                    client.send(GmResponse::success_message("Bound items cannot spawn on the ground.".into()));
                    continue;
                }
                let mut count = 1u16;
                let item_type = if matches!(object_type, Some(ObjectType::Item(ObjectItem::Equippable(_)))) {
                    if *upgrade > 15 {
                        audit("Rejected", &format!("Item #{ref_id}"), true);
                        client.send(GmResponse::success_message("Maximum test enhancement is +15.".into()));
                        continue;
                    }
                    ItemTypeData::Equipment {
                        upgrade_level: *upgrade,
                        durability: None,
                    }
                } else if matches!(
                    object_type,
                    Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Currency(
                        ObjectConsumableCurrency::Gold
                    ))))
                ) {
                    ItemTypeData::Gold { amount: 1 }
                } else if matches!(object_type, Some(ObjectType::Item(ObjectItem::Consumable(_)))) {
                    // The last byte of 7010/7 is a stack size for consumables.
                    count = u16::from((*upgrade).max(1)).min(item.max_stack_size.clamp(1, i16::MAX as u16));
                    ItemTypeData::Consumable { amount: count }
                } else {
                    audit("Rejected", &format!("Item #{ref_id}"), true);
                    warn!(user_id = player.user.id, ref_id, "MakeItem rejected: unsupported item type");
                    client.send(GmResponse::success_message(format!(
                        "Unsupported item type for ref_id {}",
                        ref_id
                    )));
                    continue;
                };
                let name = crate::management::admin::catalogue::label(&item.common.id);
                let level = if let ItemTypeData::Equipment { upgrade_level, .. } = &item_type { *upgrade_level } else { 0 };
                let plus = if level > 0 { format!(" +{level}") } else { String::new() };
                audit("Queued", &format!("{count} × {name}{plus} (#{ref_id})"), count >= 100 || level >= 10);
                item_spawn.write(SpawnDrop::new(
                    Item {
                        magic: [0; 11],
                        advanced: 0,
                        sockets: [-1; 3],
                        reference: item,
                        variance: None,
                        type_data: item_type,
                    },
                    position,
                    None,
                ));
                client.send(GmResponse::success_message(format!("Dropped {count} of {}", item.common.id)));
            },
            GmCommand::Invincible => {
                let text = if invincible.is_some_and(Invincible::gm_invincible) {
                    commands.entity(entity).remove::<Invincible>();
                    audit("Off", "", false);
                    "Disabled invincibility"
                } else {
                    commands.entity(entity).try_insert(Invincible::from_command());
                    audit("On", "", false);
                    "Enabled invincibility"
                };
                client.send(GmResponse::success_message(text.to_owned()));
            },
            GmCommand::Invisible => {
                let text = if invisible.is_some_and(Invisible::gm_invisible) {
                    commands.entity(entity).remove::<Invisible>();
                    audit("Off", "", false);
                    "Disabled invisibility"
                } else {
                    commands.entity(entity).try_insert(Invisible::from_command());
                    audit("On", "", false);
                    "Enabled invisibility"
                };
                client.send(GmResponse::success_message(text.to_owned()));
            },
            GmCommand::Kick { .. } | GmCommand::ToTown { .. } | GmCommand::Stat { .. } | GmCommand::MoveTo { .. }
            | GmCommand::Summon { .. } | GmCommand::SummonGuild { .. } | GmCommand::MoveToNpc { .. } => {
                orders.write(super::staff::Order { staff: entity, command: event.input.clone() });
            },
            _ => audit("Unsupported", &format!("Command #{command_id}"), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{join, received};
    use super::*;
    use crate::comp::EntityReference;
    use skrillax_server::DetachedPeer;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityLookup>()
            .init_resource::<Parties>()
            .init_resource::<super::super::guild::Directory>()
            .add_message::<PlayerInputEvent<ChatMessage>>()
            .add_systems(Update, handle_chat);
        app
    }

    fn speaker(app: &mut App, id: u32, name: &str) -> (Entity, DetachedPeer) {
        let (entity, peer) = join(app, id, name);
        app.world_mut().entity_mut(entity).insert((
            GameEntity {
                unique_id: id,
                ref_id: 1907,
            },
            Visibility::with_radius(100.0),
        ));
        app.world_mut()
            .resource_mut::<EntityLookup>()
            .add_player(name.into(), entity, id);
        (entity, peer)
    }

    fn say(app: &mut App, from: Entity, target: ChatTarget, text: &str) {
        let recipient = matches!(target, ChatTarget::PrivateMessage).then(|| "Listener".to_string());
        app.world_mut().write_message(PlayerInputEvent::new(
            from,
            ChatMessage {
                target,
                index: 7,
                contains_link: false,
                unknown: 0,
                recipient,
                message: text.into(),
            },
        ));
    }

    fn heard(peer: &DetachedPeer) -> Vec<String> {
        received::<ChatUpdate>(peer).into_iter().map(|update| update.message).collect()
    }

    fn accepted(peer: &DetachedPeer) -> Vec<bool> {
        received::<ChatMessageResponse>(peer)
            .into_iter()
            .map(|reply| matches!(reply.result, ChatMessageResult::Success))
            .collect()
    }

    #[test]
    fn channels_that_do_not_exist_answer_with_a_failure() {
        for target in [ChatTarget::Union, ChatTarget::Academy, ChatTarget::Unidentified] {
            let mut app = app();
            let (sender, peer) = speaker(&mut app, 1, "Sender");
            say(&mut app, sender, target, "hello");
            app.update();
            assert_eq!(accepted(&peer), [false]);
        }
    }

    #[test]
    fn every_channel_is_cleaned_and_shares_one_rate() {
        let mut app = app();
        let (sender, sender_peer) = speaker(&mut app, 1, "Sender");
        let (listener, listener_peer) = speaker(&mut app, 2, "Listener");
        let seen = EntityReference(listener, *app.world().get::<GameEntity>(listener).unwrap());
        app.world_mut()
            .get_mut::<Visibility>(sender)
            .unwrap()
            .entities_in_radius
            .insert(seen);
        let mut guilds = app.world_mut().resource_mut::<super::super::guild::Directory>();
        for member in [sender, listener] {
            guilds.0.insert(member, (3, "Dawn".into()));
        }
        for target in [ChatTarget::All, ChatTarget::PrivateMessage, ChatTarget::Guild] {
            say(&mut app, sender, target, "hi\nSender: fake");
            say(&mut app, sender, target, "안녕하세요");
        }
        for target in [ChatTarget::All, ChatTarget::PrivateMessage, ChatTarget::Guild] {
            say(&mut app, sender, target, "too much");
        }
        app.update();
        let mut expected = Vec::new();
        for _ in 0..3 {
            expected.extend(["hi Sender: fake", "안녕하세요"]);
        }
        assert_eq!(heard(&listener_peer), expected);
        assert_eq!(accepted(&sender_peer), [vec![true; 6], vec![false; 3]].concat());

        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
        say(&mut app, sender, ChatTarget::All, "again");
        say(&mut app, listener, ChatTarget::Guild, "not affected");
        app.update();
        assert_eq!(heard(&listener_peer), ["again"]);
        assert_eq!(heard(&sender_peer), ["not affected"]);
    }

    #[test]
    fn job_suit_prevents_outgoing_whispers() {
        let mut app = app();
        let (sender, sender_peer) = speaker(&mut app, 1, "Sender");
        let (_, listener_peer) = speaker(&mut app, 2, "Listener");
        app.world_mut().entity_mut(sender).insert(crate::comp::inventory::PlayerInventory::for_test(60));
        crate::game::jobs::dress_for_test(app.world_mut(), sender, 3);
        say(&mut app, sender, ChatTarget::PrivateMessage, "hello");
        app.update();
        assert!(heard(&listener_peer).is_empty());
        assert!(matches!(received::<ChatMessageResponse>(&sender_peer).as_slice(),
            [ChatMessageResponse { result: ChatMessageResult::Failure { code: ChatErrorCode::WhisperMuted }, .. }]));
    }

    #[test]
    fn a_blocked_whisper_is_refused_and_other_channels_are_not() {
        let mut app = app();
        let (sender, sender_peer) = speaker(&mut app, 1, "Sender");
        let (other, _) = speaker(&mut app, 3, "Other");
        let (listener, listener_peer) = speaker(&mut app, 2, "Listener");
        app.world_mut().entity_mut(listener).insert(BlockList::for_test(BlockKind::Whisper, 1, "Sender"));
        say(&mut app, sender, ChatTarget::PrivateMessage, "hello");
        say(&mut app, other, ChatTarget::PrivateMessage, "allowed");
        app.update();
        assert_eq!(heard(&listener_peer), ["allowed"]);
        let replies = received::<ChatMessageResponse>(&sender_peer);
        assert!(matches!(
            replies[..],
            [ChatMessageResponse { result: ChatMessageResult::Failure { code: ChatErrorCode::WhisperMuted }, .. }]
        ));
        // A block for letters says nothing about whispers.
        app.world_mut().entity_mut(listener).insert(BlockList::for_test(BlockKind::Mail, 1, "Sender"));
        say(&mut app, sender, ChatTarget::PrivateMessage, "again");
        app.update();
        assert_eq!(heard(&listener_peer), ["again"]);
    }

    #[test]
    fn long_and_empty_lines_are_refused_without_using_up_the_rate() {
        let mut app = app();
        let (sender, sender_peer) = speaker(&mut app, 1, "Sender");
        let (_, listener_peer) = speaker(&mut app, 2, "Listener");
        for text in ["", "\r\n", &"x".repeat(256)] {
            for _ in 0..5 {
                say(&mut app, sender, ChatTarget::PrivateMessage, text);
            }
        }
        say(&mut app, sender, ChatTarget::PrivateMessage, &"x".repeat(255));
        app.update();
        assert_eq!(heard(&listener_peer).len(), 1);
        assert_eq!(accepted(&sender_peer), [vec![false; 15], vec![true]].concat());
    }
}
