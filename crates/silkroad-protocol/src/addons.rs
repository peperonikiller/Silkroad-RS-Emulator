//! Optional RustyRoad v1 personal combat telemetry. No entity queries or actions.
use skrillax_packet::Packet;
use skrillax_serde::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7f73)]
pub struct Subscribe {
    pub version: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xbf73)]
pub struct Damage {
    /// Both zero acknowledge the subscription.
    pub actor: u32,
    pub skill: u32,
    pub removed: u32,
}
