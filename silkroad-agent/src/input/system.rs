use crate::comp::net::{Client, LastAction};
use crate::comp::Health;
use crate::config::{get_config, GameConfig};
use crate::game::recovery::Recovery;
use crate::event::ClientDisconnectedEvent;
use crate::input::events::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::attendance::AttendanceRequest;
use silkroad_protocol::auth::{AuthRequest, CancelLogout, LogoutRequest};
use silkroad_protocol::character::{CharacterJoinRequest, CharacterListRequest, FinishLoading, MacroRequest};
use silkroad_protocol::chat::ChatMessage;
use silkroad_protocol::community::{MentorPageRequest, MentorPageResponse};
use silkroad_protocol::local_guild::{GuildRequest,GuildCreate,GuildBreak,GuildLeave,GuildInvite,GuildKick,GuildTransfer,GuildPermissions};
use silkroad_protocol::combat::PerformAction;
use silkroad_protocol::world::BerserkRequest;
use silkroad_protocol::gm::GmCommand;
use silkroad_protocol::inventory::{
    ConsignmentList, InventoryOperation, BuybackRequest, ItemRepairRequest, ItemUseRequest, ReverseList, ReverseSave, OpenItemMall, StorageOpenRequest,
};
use silkroad_protocol::item_chest::{
    ItemChestClaimRequest, ItemChestClose, ItemChestHistoryRequest, ItemChestListRequest,
};
use silkroad_protocol::magic_pop::{MagicPopOpenRequest, MagicPopPlayRequest};
use silkroad_protocol::movement::{PlayerMovementRequest, Rotation, SetMovementMode};
use silkroad_protocol::party::{
    InvitationAnswer, PartyCreateRequest, PartyInviteRequest, PartyAppointRequest, PartyKickRequest, PartyLeaveRequest,
    PartyMatchingAnswer, PartyMatchingApply, PartyMatchingDelete, PartyMatchingEdit,
    PartyMatchingInspect, PartyMatchingListRequest, PartyMatchingPublish,
};
use silkroad_protocol::quest::{AbandonQuest, AcceptQuest, QuestDialogueSelection, SelectQuestReward};
use silkroad_protocol::skill::{HotbarUpdate, LearnSkill, LevelUpMastery};
use silkroad_protocol::world::{
    CancelReturn, GateTravel, IncreaseInt, IncreaseStr, NpcTalkRequest, RebirthRequest, SetReturnPoint, TargetEntity, UnTargetEntity,
    UpdateGameGuide, WorldResetReady,
};
use silkroad_protocol::{IdentityInformation, KeepAlive};
use skrillax_packet::Packet;
use skrillax_stream::stream::DynamicPacket;
use std::time::Instant;

macro_rules! handle_packets {
    ($packet:expr, $cmd:expr, $entity:expr, [$( $ty:ty ),*]) => {{
        match $packet.opcode() {
            $(
                <$ty>::ID => {
                    $cmd.write_message(crate::input::events::PlayerInputEvent::new(
                        $entity,
                        $packet.into_packet::<$ty>()?
                    ));
                }
            )*
            unhandled => {
                println!("Unhandled packet opcode: {unhandled}");
            }
        }
    }};
}

fn dispatch_events(packet: DynamicPacket, cmd: &mut Commands, entity: Entity) -> Result<(), DynamicPacket> {
    if packet.opcode() == KeepAlive::ID {
        return Ok(());
    }
    #[cfg(feature = "player-exchange")]
    let packet = match crate::game::exchange::classify(packet) {
        Ok(request) => {
            cmd.write_message(PlayerInputEvent::new(entity, request));
            return Ok(());
        },
        Err(other) => other,
    };
    use silkroad_protocol::community::*;
    #[cfg(feature = "riding-horses")]
    if matches!(packet.opcode(), silkroad_protocol::mounts::RideRequest::ID | silkroad_protocol::mounts::CompanionRequest::ID | silkroad_protocol::mounts::DismissPet::ID) {
        handle_packets!(packet, cmd, entity, [silkroad_protocol::mounts::RideRequest, silkroad_protocol::mounts::CompanionRequest, silkroad_protocol::mounts::DismissPet]);
        return Ok(());
    }
    macro_rules! friend {
        ($packet:ty, $variant:ident) => {
            if packet.opcode() == <$packet>::ID {
                let command = FriendCommand::$variant(packet.into_packet::<$packet>()?);
                cmd.write_message(PlayerInputEvent::new(entity, command));
                return Ok(());
            }
        };
    }
    friend!(AddFriend, Add);
    friend!(FriendAnswer, Answer);
    friend!(DeleteFriend, Remove);
    friend!(CreateFriendGroup, CreateGroup);
    friend!(DeleteFriendGroup, RemoveGroup);
    friend!(MoveFriend, Move);
    // Preserve order even when an exit and cancellation arrive in the same tick.
    if matches!(packet.opcode(), LogoutRequest::ID | CancelLogout::ID) {
        use crate::game::logout::ExitCommand;
        let request = if packet.opcode() == LogoutRequest::ID {
            ExitCommand::Begin(packet.into_packet::<LogoutRequest>()?.mode)
        } else {
            packet.into_packet::<CancelLogout>()?;
            ExitCommand::Cancel
        };
        cmd.write_message(PlayerInputEvent::new(entity, request));
        return Ok(());
    }
    if packet.opcode() == silkroad_protocol::movement::StopMovement::ID {
        let stop = packet.into_packet::<silkroad_protocol::movement::StopMovement>()?;
        cmd.write_message(crate::input::events::PlayerInputEvent::new(
            entity, PlayerMovementRequest::from(stop),
        ));
        return Ok(());
    }

    handle_packets!(
        packet,
        cmd,
        entity,
        [
            ChatMessage,
            silkroad_protocol::mail::MailRequest,
            silkroad_protocol::mail::ClaimMail,
            GuildRequest,
            GuildCreate,
            GuildBreak,
            GuildLeave,
            GuildInvite,
            GuildKick,
            GuildTransfer,
            GuildPermissions,
            IncreaseInt,
            IncreaseStr,
            FinishLoading,
            RebirthRequest,
            SetReturnPoint,
            GateTravel,
            CancelReturn,
            WorldResetReady,
            GmCommand,
            TargetEntity,
            NpcTalkRequest,
            QuestDialogueSelection,
            AcceptQuest,
            SelectQuestReward,
            AbandonQuest,
            PerformAction,
            BerserkRequest,
            PartyCreateRequest,
            PartyInviteRequest,
            InvitationAnswer,
            PartyAppointRequest,
            PartyKickRequest,
            PartyLeaveRequest,
            PartyMatchingListRequest,
            PartyMatchingPublish,
            PartyMatchingEdit,
            PartyMatchingDelete,
            PartyMatchingApply,
            PartyMatchingAnswer,
            PartyMatchingInspect,
            AttendanceRequest,
            UnTargetEntity,
            UpdateGameGuide,
            CharacterListRequest,
            CharacterJoinRequest,
            AuthRequest,
            silkroad_protocol::world::EmoteRequest,
            silkroad_protocol::world::AppearanceRequest,
            silkroad_protocol::inventory::TradesAllowedResponse,
            HotbarUpdate,
            LearnSkill,
            LevelUpMastery,
            InventoryOperation,
            StorageOpenRequest,
            ItemChestListRequest,
            ItemChestClaimRequest,
            ItemChestHistoryRequest,
            ItemChestClose,
            silkroad_protocol::alchemy::ReinforceRequest,
            silkroad_protocol::alchemy::StoneRequest,
            silkroad_protocol::alchemy::ProcessRequest,
            silkroad_protocol::alchemy::DismantleRequest,
            silkroad_protocol::alchemy::SocketRequest,
            silkroad_protocol::alchemy::UpgradeRequest,
            BuybackRequest,
            ItemRepairRequest,
            ItemUseRequest,
            ReverseList,
            ReverseSave,
            MacroRequest,
            OpenItemMall,
            ConsignmentList,
            PlayerMovementRequest,
            SetMovementMode,
            silkroad_protocol::movement::StanceRequest,
            IdentityInformation,
            MagicPopOpenRequest,
            MagicPopPlayRequest,
            Rotation
        ]
    );
    Ok(())
}

pub(crate) fn handle_packet_inputs(
    mut query: Query<(Entity, &Client, &mut LastAction, Option<&Health>, Option<&Recovery>)>,
    mut cmd: Commands,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut disconnect_events: MessageWriter<ClientDisconnectedEvent>,
) {
    for (entity, client, mut last_action, health, recovery) in query.iter_mut() {
        let mut had_action = false;
        loop {
            match client.next() {
                Ok(Some(packet)) => {
                    had_action = true;
                    if !accepts_player_packet(packet.opcode(), health, recovery, time.elapsed()) {
                        continue;
                    }

                    if packet.opcode() == MentorPageRequest::ID && health.is_some() {
                        if let Some(request) = packet.as_packet::<MentorPageRequest>() {
                            tracing::debug!(page = request.page, "Mentor matching list requested");
                            client.send(MentorPageResponse::empty());
                        }
                        continue;
                    }
                    if let Err(invalid) = dispatch_events(packet, &mut cmd, entity) {
                        println!("Packet had opcode different from type: {:?}", invalid.opcode());
                    }
                },
                Ok(None) => {
                    break;
                },
                Err(_) => {
                    disconnect_events.write(ClientDisconnectedEvent(entity));
                    break;
                },
            }
        }

        let last_tick_time = time.last_update().unwrap_or_else(Instant::now);
        if had_action {
            last_action.0 = last_tick_time;
        }

        if last_tick_time.duration_since(last_action.0).as_secs() > settings.client_timeout.into() {
            disconnect_events.write(ClientDisconnectedEvent(entity));
        }
    }
}

fn accepts_player_packet(opcode: u16, health: Option<&Health>, recovery: Option<&Recovery>, now: std::time::Duration) -> bool {
    if matches!(opcode, KeepAlive::ID | LogoutRequest::ID | CancelLogout::ID) {
        return true;
    }
    if let Some(recovery) = recovery {
        return recovery.accepts(opcode, now);
    }
    !health.is_some_and(Health::is_dead)
        || matches!(opcode, RebirthRequest::ID | FinishLoading::ID | ChatMessage::ID | GuildRequest::ID | PartyLeaveRequest::ID | InvitationAnswer::ID)
}

fn send_identity_information(client: &Client, port: u16) {
    client.send(IdentityInformation::new_agent(0, port))
}

pub(crate) fn handle_identity_information(
    mut reader: MessageReader<PlayerInputEvent<IdentityInformation>>,
    query: Query<&Client>,
) {
    let port = get_config().listen_port;
    reader.read().for_each(|event| {
        let client = query.get(event.player).unwrap();
        send_identity_information(client, port);
    });
}
