use crate::comp::inventory::PlayerInventory;
use crate::comp::net::{Client, LastAction, LastGameplayInput};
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
use silkroad_protocol::gm::{GmCommand, RoleQuery, RoleReply};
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
use skrillax_server::{LogLimit, Received};
use std::time::Instant;

/// Packets handled per client and tick. The rest stays queued in order for the
/// next tick, and a full queue stops the network reader. At the default 128
/// ticks per second this is 2048 packets per second, far beyond real play.
const PACKET_BUDGET: usize = 16;
/// Signing in and picking a character is a slow exchange of single requests,
/// some of which reach the database.
const LOBBY_PACKET_BUDGET: usize = 4;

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
            _ => return Err($packet),
        }
    }};
}

/// Returns the packet when nothing handles it, or its type does not match its opcode.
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
    let packet = match crate::game::stall::classify(packet) {
        Ok(request) => {
            cmd.write_message(PlayerInputEvent::new(entity, request));
            return Ok(());
        },
        Err(other) => other,
    };
    let packet = match crate::game::consignment::classify(packet) {
        Ok(request) => {
            cmd.write_message(PlayerInputEvent::new(entity, request));
            return Ok(());
        },
        Err(other) => other,
    };
    use silkroad_protocol::community::*;
    #[cfg(feature = "riding-horses")]
    if packet.opcode() == silkroad_protocol::mounts::RideRequest::ID {
        handle_packets!(packet, cmd, entity, [silkroad_protocol::mounts::RideRequest]);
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
            silkroad_protocol::block_list::BlockRequest,
            silkroad_protocol::titles::TitleRequest,
            silkroad_protocol::union_party::UnionCreateRequest,
            silkroad_protocol::union_party::UnionInviteRequest,
            silkroad_protocol::union_party::UnionLeaveRequest,
            MentorPageRequest,
            silkroad_protocol::renaming::RenameRequest,
            silkroad_protocol::academy::PanelQuery,
            silkroad_protocol::academy::AcademyFound,
            silkroad_protocol::academy::AcademyDisband,
            silkroad_protocol::academy::AcademyInvite,
            silkroad_protocol::academy::AcademyBan,
            silkroad_protocol::academy::AcademyLeave,
            silkroad_protocol::academy::AcademyGraduate,
            silkroad_protocol::academy::AcademyForceGraduate,
            silkroad_protocol::academy::AcademyNotice,
            silkroad_protocol::academy::AcademyPublish,
            silkroad_protocol::academy::AcademyEdit,
            silkroad_protocol::academy::AcademyUnpublish,
            silkroad_protocol::academy::AcademyApply,
            silkroad_protocol::academy::AcademyApplicantAnswer,
            silkroad_protocol::academy::AcademyRankingRequest,
            silkroad_protocol::academy::AcademyPassBuff,
            silkroad_protocol::guild_extras::NoticeRequest,
            silkroad_protocol::guild_extras::ContributeRequest,
            silkroad_protocol::guild_extras::LevelUpRequest,
            silkroad_protocol::guild_extras::TitleRequest,
            silkroad_protocol::guild_extras::AllianceInvite,
            silkroad_protocol::guild_extras::AllianceLeave,
            silkroad_protocol::guild_extras::AllianceExpel,
            silkroad_protocol::guild_extras::StorageOpen,
            silkroad_protocol::guild_extras::StorageClose,
            silkroad_protocol::guild_extras::StorageContent,
            silkroad_protocol::guild_events::HistoryRequest,
            silkroad_protocol::guild_events::ElectionRequest,
            silkroad_protocol::guild_events::BallotRequest,
            silkroad_protocol::guild_events::VoteRequest,
            silkroad_protocol::guild_events::RecallAnswer,
            silkroad_protocol::guild_war::WarRequest,
            silkroad_protocol::guild_war::WarEndRequest,
            silkroad_protocol::guild_war::WarRewardRequest,
            silkroad_protocol::guild_war::WarRewardQuestion,
            silkroad_protocol::guild_war::RoleRequest,
            silkroad_protocol::guild_crest::CrestRequest,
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
            silkroad_protocol::boosters::UseLentItem,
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
            silkroad_protocol::inventory::OpenSecureMall,
            ConsignmentList,
            PlayerMovementRequest,
            SetMovementMode,
            silkroad_protocol::movement::StanceRequest,
            IdentityInformation,
            MagicPopOpenRequest,
            MagicPopPlayRequest,
            silkroad_protocol::item_link::ItemLinkCreate,
            silkroad_protocol::item_link::ItemLinkAnnounce,
            silkroad_protocol::party_guide::MapPin,
            silkroad_protocol::party_guide::ReversePartyRequest,
            silkroad_protocol::target_support::TargetSupport,
            silkroad_protocol::mounts::CompanionRequest,
            silkroad_protocol::mounts::DismissPet,
            silkroad_protocol::companions::PetReleaseRequest,
            silkroad_protocol::companions::SellTransport,
            silkroad_protocol::christmas::SockRequest,
            silkroad_protocol::egypt_temple::TemplePointsRequest,
            silkroad_protocol::egypt_temple::TemplePointsRefresh,
            silkroad_protocol::world::CancelBerserkLook,
            silkroad_protocol::guild_extras::MercenaryAbilityRequest,
            silkroad_protocol::companions::DismissMercenaries,
            silkroad_protocol::companions::PetRenameRequest,
            silkroad_protocol::companions::PetSettingsRequest,
            silkroad_protocol::fellow::FellowSkillSwitch,
            silkroad_protocol::fellow::FellowSkillRemoval,
            silkroad_protocol::fellow::FellowGrowthRequest,
            silkroad_protocol::fellow::FellowRepairRequest,
            silkroad_protocol::jobs::JobRequest,
            silkroad_protocol::free_pvp::FreePvpRequest,
            silkroad_protocol::withdrawal::WithdrawSkillRequest,
            silkroad_protocol::withdrawal::RecallRequest,
            silkroad_protocol::unavailable::ModeThreeRequest,
            silkroad_protocol::unavailable::LegacyNpcRequest,
            silkroad_protocol::unavailable::LegacyContributionRequest,
            silkroad_protocol::unavailable::StallEffectEndRequest,
            silkroad_protocol::unavailable::FormerStorageRequest,
            silkroad_protocol::unavailable::JoinSurveyRequest,
            silkroad_protocol::unavailable::GemAppraisalRequest,
            silkroad_protocol::withdrawal::WithdrawMasteryRequest,
            silkroad_protocol::crafting::LearnRecipeRequest,
            silkroad_protocol::crafting::CraftRequest,
            silkroad_protocol::dungeon::CallListRequest,
            silkroad_protocol::dungeon::CallRequest,
            silkroad_protocol::dungeon::CallAnswer,
            silkroad_protocol::dungeon::LeaveDungeonRequest,
            silkroad_protocol::dungeon::BattlefieldRequest,
            silkroad_protocol::dungeon::MorphRequest,
            silkroad_protocol::dungeon::ShadowsRequest,
            silkroad_protocol::item_exchange::ItemExchangeRequest,
            silkroad_protocol::item_exchange::EquipmentExchangeRequest,
            silkroad_protocol::item_box::OpenBoxRequest,
            silkroad_protocol::quest::CancelGathering,
            silkroad_protocol::quest::EndScene,
            silkroad_protocol::balloon::BalloonRequest,
            silkroad_protocol::prize_draw::PrizeTableRequest,
            silkroad_protocol::prize_draw::EnterPrizeDraw,
            silkroad_protocol::avatar_options::AvatarOptionRequest,
            silkroad_protocol::battle_arena::BattleArenaRequest,
            silkroad_protocol::capture_flag::FlagRegistration,
            silkroad_protocol::survival_arena::SurvivalRequest,
            silkroad_protocol::survival_arena::RankingRequest,
            silkroad_protocol::fortress::FortressReturn,
            silkroad_protocol::fortress::ManageRequest,
            Rotation
        ]
    );
    Ok(())
}

// Count explicit client commands, never periodic polls, rotation, automatic
// potion use, server combat ticks, stall sales or connection maintenance.
fn counts_for_silk(opcode: u16) -> bool {
    use silkroad_protocol::stall::*;
    matches!(opcode,
        PlayerMovementRequest::ID | silkroad_protocol::movement::StopMovement::ID | SetMovementMode::ID
        | ChatMessage::ID | TargetEntity::ID | UnTargetEntity::ID | PerformAction::ID | BerserkRequest::ID
        | NpcTalkRequest::ID | GateTravel::ID | RebirthRequest::ID | AcceptQuest::ID | AbandonQuest::ID
        | QuestDialogueSelection::ID | SelectQuestReward::ID | HotbarUpdate::ID | LearnSkill::ID
        | LevelUpMastery::ID | IncreaseInt::ID | IncreaseStr::ID | InventoryOperation::ID
        | StorageOpenRequest::ID | ItemChestClaimRequest::ID | ItemRepairRequest::ID | BuybackRequest::ID
        | PartyInviteRequest::ID | PartyCreateRequest::ID | InvitationAnswer::ID | PartyLeaveRequest::ID
        | GuildInvite::ID | GuildLeave::ID | silkroad_protocol::world::EmoteRequest::ID
        | StallCreate::ID | StallUpdate::ID | StallClose::ID | StallEnter::ID | StallBuy::ID | StallLeave::ID
        | silkroad_protocol::stall_network::StallNetworkBuy::ID | MagicPopPlayRequest::ID
        | silkroad_protocol::alchemy::ReinforceRequest::ID | silkroad_protocol::alchemy::StoneRequest::ID
        | silkroad_protocol::alchemy::ProcessRequest::ID | silkroad_protocol::alchemy::DismantleRequest::ID
        | silkroad_protocol::alchemy::SocketRequest::ID | silkroad_protocol::alchemy::UpgradeRequest::ID
    )
}

pub(crate) fn handle_packet_inputs(
    players: Query<(&crate::comp::player::Player, &crate::comp::GameEntity)>,
    mut query: Query<(Entity, &Client, &mut LastAction, Option<&Health>, Option<&Recovery>, Has<crate::game::stall::StallBanner>, Option<&PlayerInventory>, Has<crate::game::jobs::ChangingOutfit>), (Without<crate::game::macro_settings::hunt::OfflineHunt>,Without<crate::game::stall::web::Detached>)>,
    mut cmd: Commands,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut disconnect_events: MessageWriter<ClientDisconnectedEvent>,
    mut unhandled: Local<LogLimit>,
) {
    for (entity, client, mut last_action, health, recovery, stall, bag, changing_outfit) in query.iter_mut() {
        let mut had_action = false;
        let mut active = false;
        let budget = if health.is_some() { PACKET_BUDGET } else { LOBBY_PACKET_BUDGET };
        for _ in 0..budget {
            match client.next_received() {
                Ok(Some(Received { packet, length })) => {
                    had_action = true;
                    // The only item that the client sends for a dead player (00C92034).
                    let rises = recovery.is_none() && bag.is_some_and(|bag| {
                        packet.as_packet::<ItemUseRequest>().is_some_and(|request| crate::game::boosters::raises_the_dead(bag, request))
                    });
                    if !(rises || accepts_player_packet(packet.opcode(), health, recovery, time.elapsed()))
                        || (changing_outfit && !matches!(packet.opcode(), KeepAlive::ID | LogoutRequest::ID
                            | CancelLogout::ID | ChatMessage::ID | WorldResetReady::ID | FinishLoading::ID))
                        || (stall && crate::game::stall::blocked_for_owner(packet.opcode()))
                    {
                        continue;
                    }

                    if let Some(req) = packet.as_packet::<RoleQuery>() {
                        if req.version == RoleReply::VERSION && health.is_some() {
                            if let Ok((player, actor)) = players.get(entity) {
                                use silkroad_agent_persistence::GameRole;
                                // Player::from_loaded already applied this character's scoped grants.
                                let role = match player.user.permissions.effective_role() {
                                    GameRole::Player => RoleReply::PLAYER,
                                    GameRole::GameMaster => RoleReply::GM,
                                    GameRole::EventMaster => RoleReply::EM,
                                    GameRole::GameAdministrator => RoleReply::GA,
                                    GameRole::Developer => RoleReply::DEVELOPER,
                                };
                                client.send(RoleReply { version: req.version, uid: actor.unique_id, role });
                            }
                        }
                        continue;
                    }
                    if let Some(req) = packet.as_packet::<silkroad_protocol::addons::Subscribe>() {
                        if health.is_some() && req.version == 1 {
                            cmd.entity(entity).insert(crate::comp::net::CombatFeed);
                            client.send(silkroad_protocol::addons::Damage { actor: 0, skill: 0, removed: 0 });
                        } else {
                            cmd.entity(entity).remove::<crate::comp::net::CombatFeed>();
                        }
                        continue;
                    }
                    if packet.opcode() == MentorPageRequest::ID && health.is_some() && !settings.systems.academy {
                        if let Some(request) = packet.as_packet::<MentorPageRequest>() {
                            tracing::debug!(page = request.page, "Mentor matching list requested");
                            client.send(MentorPageResponse::empty());
                        }
                        continue;
                    }
                    let gameplay = health.is_some() && counts_for_silk(packet.opcode());
                    if let Err(invalid) = dispatch_events(packet, &mut cmd, entity) {
                        if let Some(suppressed) = unhandled.permit(Instant::now()) {
                            tracing::warn!(
                                opcode = %format_args!("{:#06x}", invalid.opcode()),
                                length,
                                suppressed,
                                "Unhandled packet"
                            );
                        }
                    } else {
                        active |= gameplay;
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
        if active {
            cmd.entity(entity).insert(LastGameplayInput(time.elapsed()));
        }
        if had_action {
            last_action.0 = last_tick_time;
        }

        if last_tick_time.duration_since(last_action.0).as_secs() > settings.client_timeout.into() {
            disconnect_events.write(ClientDisconnectedEvent(entity));
        }
    }
}

fn accepts_player_packet(opcode: u16, health: Option<&Health>, recovery: Option<&Recovery>, now: std::time::Duration) -> bool {
    // The client sends these right behind FinishLoading, also when it is dead, and most of them once per visit.
    // Without the trade setting nobody could trade with the player until the next login.
    let follows_entry = matches!(opcode, RoleQuery::ID | ConsignmentList::ID | silkroad_protocol::mail::MailRequest::ID | UpdateGameGuide::ID
        | silkroad_protocol::inventory::TradesAllowedResponse::ID);
    if follows_entry || matches!(opcode, KeepAlive::ID | LogoutRequest::ID | CancelLogout::ID) {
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
    reader.read().for_each(|event| {
        let client = query.get(event.player).unwrap();
        send_identity_information(client, get_config().listen_port);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::logout::ExitCommand;
    use silkroad_protocol::auth::LogoutMode;
    use skrillax_server::{Connection, DetachedPeer};
    use std::time::Duration;

    #[test]
    fn unavailable_requests_refuse_only_the_sender_even_on_repeat() {
        use skrillax_packet::OutgoingPacket;
        let registry = crate::net::agent_packet_registry();
        let mut app = App::new();
        crate::game::unavailable::install(&mut app);
        let (connection, peer) = Connection::detached();
        let (other, observer) = Connection::detached();
        let player = app.world_mut().spawn(Client(connection)).id();
        app.world_mut().spawn(Client(other));
        let unavailable = &[2, 0x3e, 0x18][..];
        for (op, body, expected) in [
            (0x703F, &[4, 3, 2, 1, 17][..], unavailable),
            (0x70C0, &[4, 3, 2, 1][..], unavailable),
            (0x70F6, &[1, 0, 0, 0, 2, 0, 0, 0][..], unavailable),
            (0x7160, &[5, 0, 0, 0, 6, 0, 0, 0][..], &[2, 0][..]),
            (0x7451, &[4, 3, 2, 1, 2, 0, 65, 66][..], unavailable),
            (0x7586, &[][..], &[2][..]),
            (0x758A, &[4, 3, 2, 1, 17][..], unavailable),
        ] {
            for end in 0..body.len() {
                assert!(registry.decode(op, &body[..end], &Default::default()).is_err());
            }
            for _ in 0..2 {
                let (read, packet) = registry.decode(op, body, &Default::default()).unwrap();
                assert_eq!(read, body.len());
                let world = app.world_mut();
                assert!(dispatch_events(packet, &mut world.commands(), player).is_ok());
                world.flush();
                app.update();
                let reply = registry.encode(peer.sent().unwrap(), &Default::default()).unwrap();
                let OutgoingPacket::Simple { opcode, data } = reply else { panic!("unexpected framing") };
                assert_eq!(opcode, op + 0x4000);
                assert_eq!(&data[..], expected);
                assert!(peer.sent().is_none() && observer.sent().is_none());
            }
        }
    }

    #[test]
    fn official_look_and_guild_controls_dispatch_from_wire() {
        use silkroad_protocol::companions::DismissMercenaries;
        use silkroad_protocol::guild_extras::MercenaryAbilityRequest;
        use silkroad_protocol::world::CancelBerserkLook;
        use silkroad_protocol::withdrawal::RecallRequest;
        let registry = crate::net::agent_packet_registry();
        let mut app = App::new();
        app.add_message::<PlayerInputEvent<CancelBerserkLook>>()
            .add_message::<PlayerInputEvent<MercenaryAbilityRequest>>()
            .add_message::<PlayerInputEvent<RecallRequest>>()
            .add_message::<PlayerInputEvent<DismissMercenaries>>();
        let world = app.world_mut();
        let player = world.spawn_empty().id();
        for (op, bytes) in [
            (0x7619, &[0x14, 0, 0xf1, 0xa0, 0, 0][..]),
            (0x7259, &[4, 3, 2, 1, 8][..]),
            (0x725a, &[][..]),
            (0x74f8, &[19][..]),
        ] {
            let (read, packet) = registry.decode(op, bytes, &Default::default()).unwrap();
            assert_eq!(read, bytes.len());
            assert!(dispatch_events(packet, &mut world.commands(), player).is_ok());
        }
        world.flush();
        let look = world.resource_mut::<Messages<PlayerInputEvent<CancelBerserkLook>>>().drain().next().unwrap();
        assert_eq!(look.player, player);
        assert_eq!(look.input, CancelBerserkLook { state: 0x14, active: 0, item: 41201 });
        let recall = world.resource_mut::<Messages<PlayerInputEvent<RecallRequest>>>().drain().next().unwrap();
        assert_eq!((recall.player, recall.input.slot), (player, 19));
        assert_eq!(world.resource::<Messages<PlayerInputEvent<MercenaryAbilityRequest>>>().len(), 1);
        assert_eq!(world.resource::<Messages<PlayerInputEvent<DismissMercenaries>>>().len(), 1);
    }

    #[test]
    fn shop_and_event_requests_reach_their_player_from_wire_bytes() {
        use silkroad_protocol::{christmas::SockRequest, companions::SellTransport};
        let registry = crate::net::agent_packet_registry();
        let mut app = App::new();
        app.add_message::<PlayerInputEvent<SellTransport>>()
            .add_message::<PlayerInputEvent<SockRequest>>();
        let world = app.world_mut();
        let player = world.spawn_empty().id();
        for (opcode, body) in [(0x70c7, &[4, 3, 2, 1, 3][..]), (0x70ed, &[][..])] {
            let (read, packet) = registry.decode(opcode, body, &Default::default()).unwrap();
            assert_eq!(read, body.len());
            assert!(dispatch_events(packet, &mut world.commands(), player).is_ok());
        }
        world.flush();
        let mut sales = world.resource_mut::<Messages<PlayerInputEvent<SellTransport>>>();
        let sale = sales.drain().next().unwrap();
        assert_eq!(sale.player, player);
        assert_eq!(sale.input, SellTransport { npc: 0x01020304, mode: 3 });
        let mut socks = world.resource_mut::<Messages<PlayerInputEvent<SockRequest>>>();
        assert_eq!(socks.drain().next().unwrap().player, player);
        assert!(registry.decode(0x70c7, &[4, 3, 2, 1], &Default::default()).is_err());
    }

    #[derive(Resource, Default)]
    struct Seen {
        pages: Vec<u8>,
        exits: Vec<bool>,
        busiest_tick: usize,
        disconnects: usize,
    }

    fn observe(
        mut lists: MessageReader<PlayerInputEvent<PartyMatchingListRequest>>,
        mut exits: MessageReader<PlayerInputEvent<ExitCommand>>,
        mut disconnects: MessageReader<ClientDisconnectedEvent>,
        mut seen: ResMut<Seen>,
    ) {
        let pages: Vec<_> = lists.read().map(|event| event.input.page).collect();
        seen.busiest_tick = seen.busiest_tick.max(pages.len());
        seen.pages.extend(pages);
        seen.exits
            .extend(exits.read().map(|event| matches!(event.input, ExitCommand::Begin(_))));
        seen.disconnects += disconnects.read().count();
    }

    fn app(joined: bool) -> (App, Entity, DetachedPeer) {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<Seen>()
            .insert_resource(GameConfig {
                client_timeout: 30,
                ..Default::default()
            })
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<PartyMatchingListRequest>>()
            .add_message::<PlayerInputEvent<ExitCommand>>()
            .add_systems(First, handle_packet_inputs)
            .add_systems(PostUpdate, observe);
        let (connection, peer) = Connection::detached();
        let now = Instant::now();
        app.world_mut().resource_mut::<Time<Real>>().update_with_instant(now);
        let client = app.world_mut().spawn((Client(connection), LastAction(now))).id();
        if joined {
            app.world_mut().entity_mut(client).insert(Health::new(100));
        }
        (app, client, peer)
    }

    #[test]
    fn role_query_reports_only_the_joined_session() {
        for joined in [false, true] {
            let (mut app, client, peer) = app(joined);
            let mut player = crate::comp::player::Player::for_test("[GM]Example");
            let actor = crate::comp::GameEntity { unique_id: 71, ref_id: 1 };
            player.user.permissions = player.user.permissions.for_character(true, "[GM]Example");
            app.world_mut().entity_mut(client).insert((player, actor));
            app.update();
            assert!(peer.sent().is_none());
            for version in [0, 2, 1, 1] {
                assert!(peer.push(RoleQuery { version }));
                app.update();
                if joined && version == 1 {
                    let packet = peer.sent().unwrap();
                    let reply = packet.as_packet::<RoleReply>().unwrap();
                    assert_eq!((reply.version, reply.uid, reply.role), (1, 71, RoleReply::GM));
                }
                assert!(peer.sent().is_none());
            }
        }
    }

    #[test]
    fn addons_only_subscribe_in_game_and_with_supported_version() {
        use silkroad_protocol::addons::{Subscribe, Damage};
        for joined in [false, true] {
            let (mut app, client, peer) = app(joined);
            for version in [2, 1, 0] {
                assert!(peer.push(Subscribe { version }));
                app.update();
                let enabled = joined && version == 1;
                assert_eq!(app.world().get::<crate::comp::net::CombatFeed>(client).is_some(), enabled);
                if enabled {
                    assert_eq!(peer.sent().unwrap().as_packet::<Damage>().unwrap().removed, 0);
                }
                assert!(peer.sent().is_none());
            }
        }
    }

    fn flood(joined: bool, budget: usize) {
        let (mut app, _, peer) = app(joined);
        for page in 0..100 {
            assert!(peer.push(PartyMatchingListRequest { page }));
        }
        app.update();
        assert_eq!(app.world().resource::<Seen>().pages.len(), budget);
        for _ in 0..100 {
            app.update();
        }
        let seen = app.world().resource::<Seen>();
        assert_eq!(seen.busiest_tick, budget);
        assert_eq!(seen.pages, (0..100).collect::<Vec<_>>(), "nothing lost or reordered");
        assert_eq!(seen.disconnects, 0);
    }

    #[test]
    fn a_flood_is_spread_over_ticks_in_order() {
        flood(true, PACKET_BUDGET);
    }

    #[test]
    fn a_flood_before_sign_in_gets_a_smaller_budget() {
        flood(false, LOBBY_PACKET_BUDGET);
    }

    #[test]
    fn exit_and_cancel_keep_their_order_across_the_budget_boundary() {
        let (mut app, _, peer) = app(true);
        for page in 0..PACKET_BUDGET as u8 - 1 {
            peer.push(PartyMatchingListRequest { page });
        }
        peer.push(LogoutRequest {
            mode: LogoutMode::Logout,
        });
        peer.push(CancelLogout);
        app.update();
        assert_eq!(app.world().resource::<Seen>().exits, [true]);
        app.update();
        assert_eq!(app.world().resource::<Seen>().exits, [true, false]);
    }

    #[test]
    fn idle_stall_keeps_connection_but_only_gameplay_refreshes_silk() {
        use crate::game::stall::StallBanner;
        use silkroad_protocol::{chat::ChatTarget, stall::StallSign};
        let (mut app, client, peer) = app(true);
        app.add_message::<PlayerInputEvent<ChatMessage>>();
        app.world_mut().entity_mut(client).insert(StallBanner(StallSign {
            title: "Open".into(), decoration: 0,
        }));
        let start = app.world().get::<LastAction>(client).unwrap().0;
        for second in 1..=310 {
            app.world_mut().resource_mut::<Time<Real>>().update_with_instant(start + Duration::from_secs(second));
            if second == 1 || second == 310 {
                peer.push(ChatMessage {
                    target: ChatTarget::All, index: 0, contains_link: false, unknown: 0,
                    recipient: None, message: "Hello".into(),
                });
            } else {
                peer.push(KeepAlive);
            }
            app.update();
            let activity = app.world().get::<LastGameplayInput>(client).unwrap();
            assert_eq!(activity.0.as_secs(), if second == 310 { 310 } else { 1 });
        }
        assert!(app.world().get::<StallBanner>(client).is_some());
        assert_eq!(app.world().resource::<Seen>().disconnects, 0);
        assert!(!counts_for_silk(PartyMatchingListRequest::ID));
        assert!(!counts_for_silk(Rotation::ID));
        assert!(counts_for_silk(PlayerMovementRequest::ID));
    }

    #[test]
    fn a_keepalive_still_queued_behind_a_flood_does_not_time_the_client_out() {
        let (mut app, client, peer) = app(true);
        for page in 0..100 {
            peer.push(PartyMatchingListRequest { page });
        }
        peer.push(KeepAlive);
        let start = app.world().get::<LastAction>(client).unwrap().0;
        for second in 1..=60 {
            let now = start + Duration::from_secs(second);
            app.world_mut().resource_mut::<Time<Real>>().update_with_instant(now);
            app.update();
            let expected = usize::from(second > 7 + 30);
            assert_eq!(app.world().resource::<Seen>().disconnects > 0, expected == 1, "{second}");
        }
    }

    #[test]
    fn economy_mutations_require_a_living_player_outside_recovery() {
        use silkroad_protocol::{
            consignment::{ConsignmentBuy, ConsignmentCancel, ConsignmentRegister, ConsignmentSettle},
            exchange::ExchangeApprove, item_box::OpenBoxRequest, mail::ClaimMail, stall::StallBuy,
        };

        let now = Duration::ZERO;
        let recovery = Recovery::for_test();
        let alive = Health::new(100);
        let mut dead = Health::new(100);
        dead.current_health = 0;
        for opcode in [
            // Shared by personal storage, guild storage and pet inventory.
            InventoryOperation::ID,
            ExchangeApprove::ID,
            StallBuy::ID,
            ClaimMail::ID,
            ConsignmentBuy::ID,
            ConsignmentCancel::ID,
            ConsignmentRegister::ID,
            ConsignmentSettle::ID,
            SelectQuestReward::ID,
            OpenBoxRequest::ID,
            ItemChestClaimRequest::ID,
        ] {
            assert!(accepts_player_packet(opcode, Some(&alive), None, now), "{opcode:#06x}");
            assert!(!accepts_player_packet(opcode, Some(&dead), None, now), "{opcode:#06x}");
            assert!(!accepts_player_packet(opcode, Some(&alive), Some(&recovery), now), "{opcode:#06x}");
        }
    }

    #[test]
    fn requests_that_follow_world_entry_pass_while_dead_or_loading() {
        let (now, recovery) = (Duration::ZERO, Recovery::for_test());
        let mut dead = Health::new(100);
        dead.current_health = 0;
        for (health, recovery) in [(None, None), (Some(&dead), None), (Some(&dead), Some(&recovery))] {
            for opcode in [0x750E, 0x70DE, 0x70EA, 0x3537] {
                assert!(accepts_player_packet(opcode, health, recovery, now), "{opcode:#06x}");
            }
        }
        assert!(!accepts_player_packet(ItemUseRequest::ID, Some(&dead), None, now));
        assert!(!accepts_player_packet(ItemUseRequest::ID, None, Some(&recovery), now));
    }

    #[test]
    fn a_closed_client_is_reported_only_after_its_queued_packets() {
        let (mut app, _, peer) = app(true);
        for page in 0..PACKET_BUDGET as u8 + 1 {
            peer.push(PartyMatchingListRequest { page });
        }
        drop(peer);
        app.update();
        assert_eq!(app.world().resource::<Seen>().disconnects, 0);
        app.update();
        let seen = app.world().resource::<Seen>();
        assert_eq!((seen.pages.len(), seen.disconnects), (PACKET_BUDGET + 1, 1));
    }
}
