mod events;
mod system;

use crate::input::system::{handle_identity_information, handle_packet_inputs};
use bevy::prelude::*;
pub use events::PlayerInputEvent;
#[cfg(test)]
pub(crate) use system::handle_packet_inputs as read_packets;
use silkroad_protocol::auth::AuthRequest;
use silkroad_protocol::character::{CharacterJoinRequest, CharacterListRequest, FinishLoading, MacroRequest};
use silkroad_protocol::chat::ChatMessage;
use silkroad_protocol::local_guild::GuildRequest;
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
use silkroad_protocol::IdentityInformation;

pub(crate) struct ReceivePlugin;

impl Plugin for ReceivePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(|old: On<bevy::ecs::lifecycle::Discard, crate::comp::net::Client>, mut commands: Commands| {
            commands.entity(old.entity).try_remove::<crate::comp::net::CombatFeed>();
        });
        app.add_systems(First, handle_packet_inputs)
            .add_message::<PlayerInputEvent<silkroad_protocol::attendance::AttendanceRequest>>()
            .add_systems(Update, handle_identity_information)
            .add_message::<PlayerInputEvent<ChatMessage>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::mail::MailRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::mail::ClaimMail>>()
            .add_message::<PlayerInputEvent<GuildRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildBreak>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildLeave>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildInvite>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildKick>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildTransfer>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildPermissions>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::local_guild::GuildCreate>>()
            .add_message::<PlayerInputEvent<IncreaseInt>>()
            .add_message::<PlayerInputEvent<IncreaseStr>>()
            .add_message::<PlayerInputEvent<FinishLoading>>()
            .add_message::<PlayerInputEvent<RebirthRequest>>()
            .add_message::<PlayerInputEvent<SetReturnPoint>>()
            .add_message::<PlayerInputEvent<GateTravel>>()
            .add_message::<PlayerInputEvent<CancelReturn>>()
            .add_message::<PlayerInputEvent<WorldResetReady>>()
            .add_message::<PlayerInputEvent<GmCommand>>()
            .add_message::<PlayerInputEvent<TargetEntity>>()
            .add_message::<PlayerInputEvent<NpcTalkRequest>>()
            .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
            .add_message::<PlayerInputEvent<AcceptQuest>>()
            .add_message::<PlayerInputEvent<SelectQuestReward>>()
            .add_message::<PlayerInputEvent<AbandonQuest>>()
            .add_message::<PlayerInputEvent<PerformAction>>()
            .add_message::<PlayerInputEvent<BerserkRequest>>()
            .add_message::<PlayerInputEvent<PartyCreateRequest>>()
            .add_message::<PlayerInputEvent<PartyInviteRequest>>()
            .add_message::<PlayerInputEvent<InvitationAnswer>>()
            .add_message::<PlayerInputEvent<PartyAppointRequest>>()
            .add_message::<PlayerInputEvent<PartyKickRequest>>()
            .add_message::<PlayerInputEvent<PartyLeaveRequest>>()
            .add_message::<PlayerInputEvent<PartyMatchingListRequest>>()
            .add_message::<PlayerInputEvent<PartyMatchingPublish>>()
            .add_message::<PlayerInputEvent<PartyMatchingEdit>>()
            .add_message::<PlayerInputEvent<PartyMatchingDelete>>()
            .add_message::<PlayerInputEvent<PartyMatchingApply>>()
            .add_message::<PlayerInputEvent<PartyMatchingAnswer>>()
            .add_message::<PlayerInputEvent<PartyMatchingInspect>>()
            .add_message::<PlayerInputEvent<UnTargetEntity>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::community::FriendCommand>>()
            .add_message::<PlayerInputEvent<UpdateGameGuide>>()
            .add_message::<PlayerInputEvent<CharacterListRequest>>()
            .add_message::<PlayerInputEvent<CharacterJoinRequest>>()
            .add_message::<PlayerInputEvent<AuthRequest>>()
            .add_message::<PlayerInputEvent<crate::game::logout::ExitCommand>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::world::EmoteRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::world::AppearanceRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::inventory::TradesAllowedResponse>>()
            .add_message::<PlayerInputEvent<HotbarUpdate>>()
            .add_message::<PlayerInputEvent<LearnSkill>>()
            .add_message::<PlayerInputEvent<LevelUpMastery>>()
            .add_message::<PlayerInputEvent<InventoryOperation>>()
            .add_message::<PlayerInputEvent<StorageOpenRequest>>()
            .add_message::<PlayerInputEvent<ItemChestListRequest>>()
            .add_message::<PlayerInputEvent<ItemChestClaimRequest>>()
            .add_message::<PlayerInputEvent<ItemChestHistoryRequest>>()
            .add_message::<PlayerInputEvent<ItemChestClose>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::alchemy::ReinforceRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::alchemy::StoneRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::alchemy::ProcessRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::alchemy::DismantleRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::alchemy::SocketRequest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::alchemy::UpgradeRequest>>()
            .add_message::<PlayerInputEvent<BuybackRequest>>()
            .add_message::<PlayerInputEvent<ItemRepairRequest>>()
            .add_message::<PlayerInputEvent<ItemUseRequest>>()
            .add_message::<PlayerInputEvent<ReverseList>>()
            .add_message::<PlayerInputEvent<ReverseSave>>()
            .add_message::<PlayerInputEvent<MacroRequest>>()
            .add_message::<PlayerInputEvent<OpenItemMall>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::inventory::OpenSecureMall>>()
            .add_message::<PlayerInputEvent<ConsignmentList>>()
            .add_message::<PlayerInputEvent<PlayerMovementRequest>>()
            .add_message::<PlayerInputEvent<SetMovementMode>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::movement::StanceRequest>>()
            .add_message::<PlayerInputEvent<IdentityInformation>>()
            .add_message::<PlayerInputEvent<MagicPopOpenRequest>>()
            .add_message::<PlayerInputEvent<MagicPopPlayRequest>>()
            .add_message::<PlayerInputEvent<Rotation>>();
    }
}
