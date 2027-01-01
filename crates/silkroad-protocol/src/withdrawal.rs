//! Taking back skills and masteries in iSRO 1.696 (`CIFSkillRemovalBox`).
//! Every layout names the client function that writes or reads it.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// 00887190 writes the absolute bag position, unlike the potion requests.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x74f8)]
pub struct RecallRequest {
    pub slot: u8,
}

/// 00DE4DE0 reads only the refusal and ignores any other first byte. After a success the client
/// waits for the character to be loaded again (00DD9EC0).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb4f8)]
pub enum RecallReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

pub mod recall_codes {
    pub const BUSY: u16 = 0x181e;
    pub const UNAVAILABLE: u16 = 0x183e;
    /// 00CDE199, entry 00CDF734, UIIT_STT_SKILL_POINT_RECALL_ERROR.
    pub const NOTHING_TO_RESET: u16 = 0x184c;
}

/// Writer 00D481D0. The client names the potion by its item ID, not its slot.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7202)]
pub struct WithdrawSkillRequest {
    pub potion: u32,
    /// The rank the player knows now.
    pub skill: u32,
    /// The rank to keep. 0 forgets the skill.
    pub keep: u8,
}

/// Writer 00D42DE0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7203)]
pub struct WithdrawMasteryRequest {
    pub potion: u32,
    pub mastery: u32,
    pub keep: u8,
}

/// Reader 00DCBC30. Empty. Opens the window for the quest potion 3673. The client aborts if the
/// window is open already.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3204)]
pub struct OpenWithdrawal;

/// Reader 00DCBAC0. The ID of the rank the player knew means that the skill is
/// forgotten. Any other ID is the rank that remains.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb202)]
pub enum WithdrawSkillReply {
    #[silkroad(value = 1)]
    Success { skill: u32 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Reader 00DCB890. It aborts if the player does not have the mastery.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb203)]
pub enum WithdrawMasteryReply {
    #[silkroad(value = 1)]
    Success { mastery: u32, level: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Texts of 00CDDF20, shared by both replies.
pub mod codes {
    pub const NOT_LEARNED: u16 = 0x7801;
    pub const INVALID_LEVEL: u16 = 0x7802;
    pub const UNKNOWN: u16 = 0x7803;
    pub const NOT_ENOUGH_GOLD: u16 = 0x7804;
    pub const NOT_ENOUGH_POTIONS: u16 = 0x7805;
    pub const REQUIRED_BY_ANOTHER_SKILL: u16 = 0x7806;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<RecallRequest>()
        .register_outgoing::<RecallReply>()
        .register_incoming::<WithdrawSkillRequest>()
        .register_incoming::<WithdrawMasteryRequest>()
        .register_outgoing::<OpenWithdrawal>()
        .register_outgoing::<WithdrawSkillReply>()
        .register_outgoing::<WithdrawMasteryReply>()
}
