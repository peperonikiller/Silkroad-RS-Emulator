//! Free PvP in iSRO 1.696. Every layout names the client function that writes
//! or reads it.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Writer 00D3FA30. 0 leaves free PvP. 1 to 5 are the teams of `PvpCape`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7516)]
pub struct FreePvpRequest {
    pub team: u8,
}

/// Reader 00DE2920. Success goes to the player and to everyone nearby.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb516)]
pub enum FreePvpReply {
    #[silkroad(value = 1)]
    Success { entity: u32, team: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

impl FreePvpReply {
    /// `UIIT_MGS_ERR_FRPVP_ON`
    pub const CANNOT_ENTER: u16 = 0x8006;
    /// `UIIT_MGS_ERR_FRPVP_OFF`
    pub const CANNOT_EXIT: u16 = 0x8008;
    /// `UIIT_MGS_ERR_FRPVP_CHANGE_TEAM`
    pub const CANNOT_CHANGE_TEAM: u16 = 0x800a;
}

/// Reader 00DB6ED0. It reads the action and the seconds only for kind 2.
/// Zero seconds clear a running countdown without a text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3041)]
pub struct CountdownStart {
    pub entity: u32,
    kind: u8,
    action: u8,
    pub seconds: u8,
}

impl CountdownStart {
    /// 00DB6ED0, actions 1 and 2 both feed the overhead timer at 00A12B80.
    /// This packet does not change teams or equip a cape.
    pub fn job_outfit(entity: u32, wearing: bool, seconds: u8) -> Self {
        Self { entity, kind: 2, action: if wearing { 1 } else { 2 }, seconds }
    }

    pub fn free_pvp(entity: u32, seconds: u8) -> Self {
        Self { entity, kind: 2, action: 1, seconds }
    }
}

/// Reader 00DB72D0. Kind 2 is free PvP. The client picks the text itself.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3042)]
pub struct CountdownCancel {
    pub entity: u32,
    kind: u8,
}

impl CountdownCancel {
    pub fn free_pvp(entity: u32) -> Self {
        Self { entity, kind: 2 }
    }
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<FreePvpRequest>()
        .register_outgoing::<FreePvpReply>()
        .register_outgoing::<CountdownStart>()
        .register_outgoing::<CountdownCancel>()
}
