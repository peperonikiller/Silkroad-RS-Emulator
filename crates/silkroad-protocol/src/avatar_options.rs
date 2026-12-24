//! Granting a magic option to an avatar item in iSRO 1.696 (`CIFGrantMagicAttributeWnd`).
//! Every layout names the client function that writes or reads it.
use crate::inventory::ItemInfo;
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Writer 00D3E340. The client sends the code name of the option, such as `MATTR_AVATAR_STR`.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x34a9)]
pub struct AvatarOptionRequest {
    /// Counts from the first equipment slot, so the bag starts at 17.
    pub slot: u8,
    pub option: String,
}

/// Reader 00DF83A0. The new item replaces the one in the slot.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x34aa)]
pub enum AvatarOptionReply {
    #[silkroad(value = 1)]
    Success {
        /// The client aborts if this is 0.
        granted: u8,
        slot: u8,
        item: ItemInfo,
    },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Texts of 00CD6ED0, category 0x1E.
pub mod codes {
    pub const FULL: u16 = 0xe006;
    pub const FAILED: u16 = 0xe007;
    pub const ONLY_AVATARS: u16 = 0xe008;
    pub const WRONG_OPTION: u16 = 0xe00a;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<AvatarOptionRequest>().register_outgoing::<AvatarOptionReply>()
}
