use crate::event::{ClientConnectedEvent, ClientDisconnectedEvent};
use crate::ext::ServerResource;
use crate::net::net::{accept, connected, disconnected};
use bevy::prelude::*;
use silkroad_protocol::auth::AuthPacketRegistryExt;
use silkroad_protocol::character::CharacterPacketRegistryExt;
use silkroad_protocol::chat::ChatPacketRegistryExt;
use silkroad_protocol::combat::CombatPacketRegistryExt;
use silkroad_protocol::community::CommunityPacketRegistryExt;
use silkroad_protocol::gm::GmPacketRegistryExt;
use silkroad_protocol::guild_crest::GuildCrestRegistryExt;
use silkroad_protocol::guild_events::GuildEventsRegistryExt;
use silkroad_protocol::guild_war::GuildWarRegistryExt;
use silkroad_protocol::guild_extras::GuildExtrasRegistryExt;
use silkroad_protocol::inventory::InventoryPacketRegistryExt;
use silkroad_protocol::item_chest::ItemChestPacketRegistryExt;
use silkroad_protocol::movement::MovementPacketRegistryExt;
use silkroad_protocol::skill::SkillPacketRegistryExt;
use silkroad_protocol::spawn::SpawnPacketRegistryExt;
use silkroad_protocol::wire_entity::WireEntityCatalog;
use silkroad_protocol::world::{StatPacketRegistryExt, WorldPacketRegistryExt};
use silkroad_protocol::BasePacketRegistryExt;
use skrillax_server::Server;
use skrillax_stream::handshake::HandshakePacketRegistryExt;
use skrillax_stream::registry::PacketRegistry;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::runtime::Runtime;

mod net;
pub(crate) use net::disconnected as despawn_disconnected;

pub struct NetworkPlugin {
    server: SocketAddr,
    runtime: Arc<Runtime>,
}

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        // Need to run this inside a `block_on` to ensure we're inside tokio and can
        // `spawn()` more tasks.
        let server = self.runtime.block_on(async {
            let packets = silkroad_protocol::party::register_agent_packets(PacketRegistry::builder());
            #[cfg(feature = "player-exchange")]
            let packets = silkroad_protocol::exchange::register_agent_packets(packets);
            let packets = silkroad_protocol::companions::register_agent_packets(packets);
            let packets = silkroad_protocol::jobs::register_agent_packets(packets);
            let packets = silkroad_protocol::free_pvp::register_agent_packets(packets);
            let packets = silkroad_protocol::withdrawal::register_agent_packets(packets);
            let packets = silkroad_protocol::crafting::register_agent_packets(packets);
            let packets = silkroad_protocol::item_exchange::register_agent_packets(packets);
            let packets = silkroad_protocol::balloon::register_agent_packets(packets);
            let packets = silkroad_protocol::christmas::register_agent_packets(packets);
            let packets = silkroad_protocol::prize_draw::register_agent_packets(packets);
            let packets = silkroad_protocol::avatar_options::register_agent_packets(packets);
            let packets = silkroad_protocol::item_lock::register_agent_packets(packets);
            let packets = silkroad_protocol::battle_arena::register_agent_packets(packets);
            let packets = silkroad_protocol::survival_arena::register_agent_packets(packets);
            let packets = silkroad_protocol::fortress::register_agent_packets(packets);
            #[cfg(feature = "riding-horses")]
            let packets = silkroad_protocol::mounts::register_agent_packets(packets);
            let packets = silkroad_protocol::stall::register_agent_packets(packets);
            let packets = silkroad_protocol::item_link::register_agent_packets(packets);
            let packets = silkroad_protocol::titles::register_agent_packets(packets);
            let packets = silkroad_protocol::party_guide::register_agent_packets(packets);
            let packets = silkroad_protocol::target_support::register_agent_packets(packets);
            let packets = silkroad_protocol::consignment::register_agent_packets(packets);
            Server::new_with_context_initializer(
                self.server,
                packets
                    .register_incoming::<silkroad_protocol::attendance::AttendanceRequest>()
                    .register_outgoing::<silkroad_protocol::attendance::AttendanceResponse>()
                    .register_outgoing::<silkroad_protocol::attendance::AttendanceIconToggle>()
                    .register_base_packets()
                    .register_active_handshake()
                    .register_auth_packets()
                    .register_character_packets()
                    .register_chat_packets()
                    .register_incoming::<silkroad_protocol::mail::MailRequest>()
                    .register_incoming::<silkroad_protocol::mail::ClaimMail>()
                    .register_outgoing::<silkroad_protocol::mail::ClaimResult>()
                    .register_outgoing::<silkroad_protocol::mail::MailReply>()
                    .register_outgoing::<silkroad_protocol::mail::NewPost>()
                    .register::<silkroad_protocol::local_guild::GuildRequest>()
                    .register::<silkroad_protocol::local_guild::GuildCreate>()
                    .register_incoming::<silkroad_protocol::local_guild::GuildBreak>()
                    .register_incoming::<silkroad_protocol::local_guild::GuildLeave>()
                    .register_incoming::<silkroad_protocol::local_guild::GuildInvite>()
                    .register_incoming::<silkroad_protocol::local_guild::GuildKick>()
                    .register_incoming::<silkroad_protocol::local_guild::GuildTransfer>()
                    .register_incoming::<silkroad_protocol::local_guild::GuildPermissions>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildBreakReply>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildLeaveReply>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildInviteReply>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildKickReply>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildTransferReply>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildPermissionsReply>()
                    .register_outgoing::<silkroad_protocol::local_guild::GuildChange>()
                    .register::<silkroad_protocol::local_guild::GuildBegin>()
                    .register::<silkroad_protocol::local_guild::GuildRoster>()
                    .register::<silkroad_protocol::local_guild::GuildEnd>()
                    .register::<silkroad_protocol::local_guild::GuildCreated>()
                    .register::<silkroad_protocol::local_guild::GuildState>()
                    .register_guild_extras_packets()
                    .register_guild_event_packets()
                    .register_guild_war_packets()
                    .register_guild_crest_packets()
                    .register_combat_packets()
                    .register_incoming::<silkroad_protocol::block_list::BlockRequest>()
                    .register_outgoing::<silkroad_protocol::block_list::BlockReply>()
                    .register_community_packets()
                    .register_gm_packets()
                    .register_inventory_packets()
                    .register_item_chest_packets()
                    .register_movement_packets()
                    .register_skill_packets()
                    .register_spawn_packets()
                    .register_stat_packets()
                    .register_world_packets()
                    .build()
                    .expect("Should be able to create registry."),
                |context| {
                    WireEntityCatalog::install(context);
                },
            )
            .expect("Should be able to create the server")
            .into()
        });

        app.insert_resource::<ServerResource>(server)
            .add_systems(First, (accept, connected))
            .add_systems(Last, disconnected)
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<ClientConnectedEvent>();
    }
}

impl NetworkPlugin {
    pub fn new(server: SocketAddr, runtime: Arc<Runtime>) -> Self {
        Self { server, runtime }
    }
}
