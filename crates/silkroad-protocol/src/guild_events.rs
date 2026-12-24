//! Guild names above characters, the history of spent points, the vote for a
//! new master and the recall of members in iSRO 1.696.
//! Every layout names the client function that writes or reads it.
use crate::local_guild::GuildAck;
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Reader 00DB69E0. A visible character got a guild. The client asserts that
/// the name is not empty and that it knows the character.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x30ff)]
pub struct GuildPlate {
    pub uid: u32,
    pub guild: u32,
    pub name: String,
    pub title: String,
    emblem: u32,
    pub alliance: u32,
    alliance_emblem: u32,
    siege: u8,
    /// With 0 the client lists the whole guild as an enemy.
    friendly: u8,
}

impl GuildPlate {
    pub fn role(&self) -> u8 {
        self.siege
    }

    pub fn new(uid: u32, guild: u32, name: String, title: String, alliance: u32) -> Self {
        Self { uid, guild, name, title, emblem: 0, alliance, alliance_emblem: 0, siege: 0, friendly: 1 }
    }

    /// The crest numbers of the guild and of its alliance, 0 for none.
    pub fn with_crests(self, emblem: u32, alliance_emblem: u32) -> Self {
        Self { emblem, alliance_emblem, ..self }
    }

    pub fn with_role(self, siege: u8) -> Self {
        Self { siege, ..self }
    }
}

/// Reader 00DC64E0. A visible character has no guild any more.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3100)]
pub struct GuildPlateGone {
    pub uid: u32,
}

/// Writer 00D40340.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7501)]
pub struct HistoryRequest {
    pub npc: u32,
}

/// Rows of the text table built in 00EB2CB0. The client has no text for a kind
/// above 8.
pub const SPENT_ON_LEVEL: u8 = 5;
pub const SPENT_ON_ITEM: u8 = 6;

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct HistoryRow {
    /// Seconds since 1970, shown in local time.
    pub time: u64,
    pub name: String,
    pub points: u32,
    pub kind: u8,
}

/// Reader 00DBC6D0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb501)]
pub enum HistoryReply {
    #[silkroad(value = 1)]
    Success {
        #[silkroad(size = 1)]
        rows: Vec<HistoryRow>,
    },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D40160.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7105)]
pub struct ElectionRequest {
    pub npc: u32,
}

/// Reader 00DBC320.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb105)]
pub struct ElectionReply {
    pub result: GuildAck,
}

/// Writer 00D49E70. The key of the vote, not an NPC.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7106)]
pub struct BallotRequest {
    pub key: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct Candidate {
    pub member: u32,
    pub votes: u8,
}

/// The only error that 00DCB110 and 00DCB0B0 have a text for. Any other one
/// ends in a fatal assertion.
pub const NO_VOTE: u16 = 0x5008;

/// Reader 00DCB110. The client must know the key and every member. The place in
/// the list is the number that `VoteRequest` and `ElectionChange` use.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb106)]
pub enum BallotReply {
    #[silkroad(value = 1)]
    Success {
        key: u32,
        remaining_ms: u32,
        #[silkroad(size = 1)]
        candidates: Vec<Candidate>,
    },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D49F20.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7107)]
pub struct VoteRequest {
    pub npc: u32,
    pub key: u32,
    pub candidate: u8,
}

/// Reader 00DCB0B0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb107)]
pub struct VoteReply {
    pub result: GuildAck,
}

/// The only kind of vote that the client knows.
pub const MASTER_VOTE: u8 = 0;
pub const NO_CANDIDATE: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum Verdict {
    #[silkroad(value = 1)]
    Elected { member: u32 },
    #[silkroad(value = 2)]
    Cancelled,
}

/// Reader 00DCB1D0. It subtracts 1 before its jump table. Kinds 0 and 2 end in
/// a fatal assertion.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3908)]
pub enum ElectionChange {
    #[silkroad(value = 1)]
    Started { key: u32, kind: u8, remaining_ms: u32 },
    #[silkroad(value = 3)]
    Ended { key: u32, verdict: Verdict },
    /// `votes` is the new count of `to`. The client compares it with its own.
    #[silkroad(value = 4)]
    Voted { key: u32, from: u8, to: u8, votes: u8 },
    #[silkroad(value = 5)]
    Remaining { key: u32, remaining_ms: u32 },
}

/// The end of a roster lists the open votes, reader 00721230.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct OpenVote {
    pub key: u32,
    pub kind: u8,
    pub remaining_ms: u32,
}

/// Reader 00DE4D20. Opens the question of the recall scroll.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7030)]
pub struct RecallOffer {
    /// Neither number may be 0. The client returns both.
    pub job: u32,
    pub sender: u32,
    /// Length of the progress bar after `RecallReply`.
    pub seconds: u32,
}

/// Writer 00D404A0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7031)]
pub struct RecallAnswer {
    pub job: u32,
    pub sender: u32,
    pub accept: u8,
}

/// Reader 00DE4C00. Success starts the progress bar.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb031)]
pub struct RecallReply {
    pub result: GuildAck,
}

pub trait GuildEventsRegistryExt {
    fn register_guild_event_packets(self) -> Self;
}

impl GuildEventsRegistryExt for skrillax_stream::registry::PacketRegistryBuilder {
    fn register_guild_event_packets(self) -> Self {
        self.register_incoming::<HistoryRequest>()
            .register_incoming::<ElectionRequest>()
            .register_incoming::<BallotRequest>()
            .register_incoming::<VoteRequest>()
            .register_incoming::<RecallAnswer>()
            .register_outgoing::<GuildPlate>()
            .register_outgoing::<GuildPlateGone>()
            .register_outgoing::<HistoryReply>()
            .register_outgoing::<ElectionReply>()
            .register_outgoing::<BallotReply>()
            .register_outgoing::<VoteReply>()
            .register_outgoing::<ElectionChange>()
            .register_outgoing::<RecallOffer>()
            .register_outgoing::<RecallReply>()
    }
}
