//! Every packet that the agent reads and writes. The stress probe includes this
//! file, so it tests each request without a list of its own.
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
use silkroad_protocol::world::{StatPacketRegistryExt, WorldPacketRegistryExt};
use silkroad_protocol::BasePacketRegistryExt;
use skrillax_stream::handshake::HandshakePacketRegistryExt;
use skrillax_stream::registry::PacketRegistry;

pub(crate) fn agent_packet_registry() -> PacketRegistry {
    let packets = silkroad_protocol::party::register_agent_packets(PacketRegistry::builder());
    #[cfg(feature = "player-exchange")]
    let packets = silkroad_protocol::exchange::register_agent_packets(packets);
    let packets = silkroad_protocol::companions::register_agent_packets(packets);
    let packets = silkroad_protocol::fellow::register_agent_packets(packets);
    let packets = silkroad_protocol::jobs::register_agent_packets(packets);
    let packets = silkroad_protocol::free_pvp::register_agent_packets(packets);
    let packets = silkroad_protocol::withdrawal::register_agent_packets(packets);
    let packets = silkroad_protocol::unavailable::register_agent_packets(packets);
    let packets = silkroad_protocol::crafting::register_agent_packets(packets);
    let packets = silkroad_protocol::item_exchange::register_agent_packets(packets);
    let packets = silkroad_protocol::item_box::register_agent_packets(packets);
    let packets = silkroad_protocol::boosters::register_agent_packets(packets);
    let packets = silkroad_protocol::dungeon::register_agent_packets(packets);
    let packets = silkroad_protocol::announcements::register_agent_packets(packets);
    let packets = silkroad_protocol::christmas::register_agent_packets(packets);
    let packets = silkroad_protocol::balloon::register_agent_packets(packets);
    let packets = silkroad_protocol::prize_draw::register_agent_packets(packets);
    let packets = silkroad_protocol::avatar_options::register_agent_packets(packets);
    let packets = silkroad_protocol::battle_arena::register_agent_packets(packets);
    let packets = silkroad_protocol::capture_flag::register_agent_packets(packets);
    let packets = silkroad_protocol::survival_arena::register_agent_packets(packets);
    let packets = silkroad_protocol::fortress::register_agent_packets(packets);
    let packets = silkroad_protocol::egypt_temple::register_agent_packets(packets);
    #[cfg(feature = "riding-horses")]
    let packets = silkroad_protocol::mounts::register_agent_packets(packets);
    let packets = silkroad_protocol::stall::register_agent_packets(packets);
    let packets = silkroad_protocol::item_link::register_agent_packets(packets);
    let packets = silkroad_protocol::titles::register_agent_packets(packets);
    let packets = silkroad_protocol::party_guide::register_agent_packets(packets);
    let packets = silkroad_protocol::target_support::register_agent_packets(packets);
    let packets = silkroad_protocol::consignment::register_agent_packets(packets);
    packets
        .register_incoming::<silkroad_protocol::attendance::AttendanceRequest>()
        .register_outgoing::<silkroad_protocol::attendance::AttendanceResponse>()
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
        .register_incoming::<silkroad_protocol::addons::Subscribe>()
        .register_outgoing::<silkroad_protocol::addons::Damage>()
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
        .expect("Should be able to create registry.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_stream::stream::{DynamicPacket, OutStreamError};

    /// A message without an encoder is dropped with a warning in the log, and no other test sees
    /// that. `300C` was lost this way for as long as the server existed.
    #[test]
    fn every_message_of_the_server_has_an_encoder() {
        const FROM_THE_CLIENT: [u16; 5] = [0x308d, 0x30c4, 0x3303, 0x347f, 0x34a9];
        let registry = agent_packet_registry();
        let mut paths = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/silkroad-protocol/src"))];
        let mut lost = std::collections::BTreeSet::new();
        let mut seen = 0;
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                paths.extend(std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path()));
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            for part in text.split("#[packet(opcode = 0x").skip(1) {
                let opcode = u16::from_str_radix(&part[..4], 16).unwrap();
                if !matches!(opcode >> 12, 0x3 | 0xb) || FROM_THE_CLIENT.contains(&opcode)
                {
                    continue;
                }
                seen += 1;
                let answer = registry.encode(DynamicPacket::from_value(opcode, ()), &Default::default());
                if matches!(answer, Err(OutStreamError::UnknownOpcode(_))) {
                    lost.insert(format!("{opcode:04X}"));
                }
            }
        }
        assert!(seen > 150, "{seen}");
        assert!(lost.is_empty(), "{lost:?}");
    }
}
