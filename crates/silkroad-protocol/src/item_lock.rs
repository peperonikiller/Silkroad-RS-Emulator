//! Locking an item to the bag in iSRO 1.696 (`CNIFSafetyDevice`).
//! Every layout names the client function that writes or reads it.
//! All slots count from the first equipment slot, so the bag starts at 17.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Writer 00885220. The player used a lock or a key.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7581)]
pub struct LockToolRequest {
    pub slot: u8,
}

/// Reader 00E05C20. Success opens the window for this tool.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb581)]
#[silkroad(size = 2)]
pub enum LockToolReply {
    #[silkroad(value = 1)]
    Success { slot: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writers 00F4AAB0 and 00F4C2A0. The player asks for an authentication code.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7583)]
pub struct LockCodeRequest;

/// Reader 00DFA040. Success opens the code field and starts a countdown of 7200.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb583)]
#[silkroad(size = 2)]
pub enum LockCodeReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D48050. It locks or unlocks, depending on the tool.
#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7580)]
pub struct LockRequest {
    pub tool: u8,
    pub target: u8,
    pub code: String,
}

/// The code is a secret of the player and stays out of every log.
impl std::fmt::Debug for LockRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LockRequest").field("tool", &self.tool).field("target", &self.target).finish_non_exhaustive()
    }
}

/// Reader 00DFD890. It aborts if one of the slots is empty, and it does not change the lock
/// icon. Only a complete item does that.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb580)]
pub enum LockReply {
    #[silkroad(value = 1)]
    Success {
        tool: u8,
        /// How many tools the slot still holds. 0 empties it.
        remaining: u32,
        target: u8,
    },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D3E2A0. The player closed the window. There is no reply.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3585)]
pub struct LockCancel;

/// Texts of 00CDE110, category 1, shared by the replies.
pub mod codes {
    pub const BUSY: u16 = 0x181e;
    /// The only error that leaves the window open.
    pub const WRONG_CODE: u16 = 0x1907;
    pub const CANNOT_BE_LOCKED: u16 = 0x1908;
    pub const NOT_LOCKED: u16 = 0x1909;
    pub const CODE_NOT_SENT: u16 = 0xb407;
    pub const TIME_OVER: u16 = 0xb408;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<LockToolRequest>()
        .register_incoming::<LockCodeRequest>()
        .register_incoming::<LockRequest>()
        .register_incoming::<LockCancel>()
        .register_outgoing::<LockToolReply>()
        .register_outgoing::<LockCodeReply>()
        .register_outgoing::<LockReply>()
}
