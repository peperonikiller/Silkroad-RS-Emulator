//! Refusal-only 1.696 routes. See Notes/2026-12-30-codex-official-verification.md.
//! No success variant until there is a verified workflow for that operation.
use crate::typed_text::TypedText;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x703F)]
pub struct ModeThreeRequest { pub npc: u32, pub slot: u8 }

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB03F)]
pub enum ModeThreeReply {
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x70C0)]
pub struct LegacyNpcRequest { pub npc: u32 }

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB0C0)]
pub enum LegacyNpcReply {
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x70F6)]
pub struct LegacyContributionRequest { pub first: u32, pub second: u32 }

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB0F6)]
pub enum LegacyContributionReply {
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x7160)]
pub struct StallEffectEndRequest { pub first: u32, pub third: u32 }

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB160)]
pub enum StallEffectEndReply {
    #[silkroad(value = 2)]
    Failure(u8),
}

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x7451)]
pub struct FormerStorageRequest { pub npc: u32, pub server: TypedText }

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB451)]
pub enum FormerStorageReply {
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x7586)]
pub struct JoinSurveyRequest;

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB586)]
pub enum JoinSurveyReply {
    #[silkroad(value = 2)]
    Failure,
}

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x758A)]
pub struct GemAppraisalRequest { pub npc: u32, pub slot: u8 }

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB58A)]
pub enum GemAppraisalReply {
    #[silkroad(value = 2)]
    Failure(u16),
}

pub fn register_agent_packets(builder: PacketRegistryBuilder) -> PacketRegistryBuilder {
    builder
        .register_incoming::<ModeThreeRequest>()
        .register_outgoing::<ModeThreeReply>()
        .register_incoming::<LegacyNpcRequest>()
        .register_outgoing::<LegacyNpcReply>()
        .register_incoming::<LegacyContributionRequest>()
        .register_outgoing::<LegacyContributionReply>()
        .register_incoming::<StallEffectEndRequest>()
        .register_outgoing::<StallEffectEndReply>()
        .register_incoming::<FormerStorageRequest>()
        .register_outgoing::<FormerStorageReply>()
        .register_incoming::<JoinSurveyRequest>()
        .register_outgoing::<JoinSurveyReply>()
        .register_incoming::<GemAppraisalRequest>()
        .register_outgoing::<GemAppraisalReply>()
}
