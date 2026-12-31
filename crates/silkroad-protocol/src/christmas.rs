//! Red socks at Event So-Ok, official 1.696.
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// 00D19AD8 tests bit 0x11 to add entry 0x15. Entry 21 dispatches 70ED at 00D2CEBD.
pub const NPC_MENU_BIT_SOCKS: u8 = 0x11;

/// 00D47DA0. The selected NPC and the item are implicit.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x70ED)]
pub struct SockRequest;

/// 00DC6290. Failure 3 means no socks, 4 means no room.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB0ED)]
pub enum SockReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(u16),
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<SockRequest>().register_outgoing::<SockReply>()
}
