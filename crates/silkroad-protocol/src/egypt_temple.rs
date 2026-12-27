//! The points of the job unions in the Egypt temple. docs/systems/egypt-temple.md has the rules.
//! Each layout names the client function that writes or reads it.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// "Temple area Point" in the menu of an NPC (00D2E7C5).
pub const NPC_MENU_BIT_TEMPLE_POINTS: u8 = 0x3c;
/// INS_TEMPLE_SETH_TELEPORT. The client shows the places inside for this one (00D1BF3A).
pub const SETH_GATE_BUILDING: u32 = 27001;
/// INS_TEMPLE_TELEPORT
pub const SHRINE_GATE_BUILDING: u32 = 27002;

/// Writer 00D47CD0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x74df)]
pub enum TemplePointsRequest {
    #[silkroad(value = 0)]
    Npc { unique_id: u32 },
    /// From the icon that `TemplePointsIcon` shows (00A80E70).
    #[silkroad(value = 1)]
    Icon,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct TempleTime {
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// Who may enter. The client aborts above 3.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum TempleUnion {
    #[default]
    #[silkroad(value = 0)]
    Nobody,
    /// Merchants and hunters.
    #[silkroad(value = 1)]
    Hunters,
    #[silkroad(value = 2)]
    Thieves,
    #[silkroad(value = 3)]
    Everybody,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct TempleStanding {
    pub entrants: TempleUnion,
    /// Beside "AP", the period in which points are collected.
    pub collected_until: TempleTime,
    /// "Next Entering time confirm"
    pub opens: TempleTime,
    /// The union of each number is inferred from the order of the icons in reputation.2dt.
    pub hunters: u32,
    pub thieves: u32,
}

/// The times of `GameNotification::ShrineOpen`, in the same order as above.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct TempleTimes {
    pub collected_until: TempleTime,
    pub opens: TempleTime,
}

/// Reader 00E05240.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb4df)]
pub enum TemplePointsReply {
    #[silkroad(value = 0)]
    Standings { anubis: TempleStanding, haroeris: TempleStanding },
    /// 1: "Only members are able to use this."
    #[silkroad(value = 1)]
    Failure { reason: u8 },
}

/// The open window asks again (00D47C30).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x74e0)]
pub struct TemplePointsRefresh;

/// Reader 00E051B0. Hunters and thieves, for Anubis with Isis and for Haroeris with Seth.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb4e0)]
pub struct TemplePointsUpdate {
    pub anubis: (u32, u32),
    pub haroeris: (u32, u32),
}

/// Reader 00E05450.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x34e1)]
pub struct TemplePointsIcon {
    pub shown: bool,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<TemplePointsRequest>()
        .register_incoming::<TemplePointsRefresh>()
        .register_outgoing::<TemplePointsReply>()
        .register_outgoing::<TemplePointsUpdate>()
        .register_outgoing::<TemplePointsIcon>()
}
