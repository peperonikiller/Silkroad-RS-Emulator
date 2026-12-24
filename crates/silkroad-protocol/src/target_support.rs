//! The "Target support" key of the official 1.696 client. See
//! docs/systems/target-support.md.
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// 0086497C. Only sent while another player is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x30C4)]
pub struct TargetSupport {
    pub player: u32,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<TargetSupport>()
}

#[cfg(test)]
#[test]
fn target_support_names_the_selected_player() {
    crate::codec_test::exact(0x30C4, TargetSupport { player: 0x01020304 }, &[4, 3, 2, 1]);
}
