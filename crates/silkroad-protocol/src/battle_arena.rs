//! Battle arena in iSRO 1.696. Every layout names the client function that
//! writes or reads it. A string is a byte string with a u16 length.
//! See docs/systems/battle-arena.md for the parts that the server does not use.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// NPC menu bit of the arena entries (00D1EA80). With it, B045 carries two
/// more words, see `StandardNpcTargetMenu::battle_arena`.
pub const NPC_MENU_BIT_BATTLE_ARENA: u8 = 0x1f;

/// How teams are formed. The client names 0 random, 1 party, 2 guild, 3 job,
/// 4 ghost and 5 job war. Ghost remains unavailable.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq, Hash)]
pub enum ArenaType {
    #[silkroad(value = 0)]
    Random,
    #[silkroad(value = 1)]
    Party,
    #[silkroad(value = 2)]
    Guild,
    #[silkroad(value = 3)]
    Job,
    #[silkroad(value = 5)]
    Styria = 5,
}

/// Rule masks of the notices and of the NPC menu. With both, the rule window
/// has two entries (00E3FA20).
pub const RULE_STYRIA: u16 = 0x0200;
pub const REGISTER_STYRIA: u8 = 4;
pub const RULE_SCORE: u16 = 0x20;
pub const RULE_FLAG: u16 = 0x40;
/// Rule numbers that the entries of that window put into 74D3.
pub const REGISTER_SCORE: u8 = 1;
pub const REGISTER_FLAG: u8 = 2;
/// Menu word that shows "cancel registration" instead of the entries.
const MENU_REGISTERED: u16 = 0x8000;

/// First word after the mask in B045 for a manager without a battle arena. Kind 4
/// has no entry (00D1EA80).
pub const MENU_NO_ARENA: u16 = 4;

/// First word after the mask in B045 (00D1EA80).
pub fn menu_word(kind: ArenaType, rules: u16, registered: bool) -> u16 {
    kind as u16 | rules | if registered { MENU_REGISTERED } else { 0 }
}

/// Writers 00D2E32F (cancel) and 00E40350. A guild registration carries member
/// IDs up to the end of the packet.
#[derive(Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x74d3)]
pub enum BattleArenaRequest {
    Register { kind: u8, rule: u8, members: Vec<u32> },
    Cancel,
}

/// No party or guild is larger than this.
const MEMBER_LIMIT: usize = 64;

impl Deserialize for BattleArenaRequest {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        match u8::read_from(reader, ctx)? {
            1 => {
                let (kind, rule) = (u8::read_from(reader, ctx)?, u8::read_from(reader, ctx)?);
                let mut rest = Vec::new();
                std::io::Read::read_to_end(&mut std::io::Read::take(reader, MEMBER_LIMIT as u64 * 4), &mut rest)?;
                let members = rest.chunks_exact(4).map(|id| u32::from_le_bytes([id[0], id[1], id[2], id[3]])).collect();
                Ok(Self::Register { kind, rule, members })
            },
            2 => Ok(Self::Cancel),
            other => Err(SerializationError::UnknownVariation(other.into(), "BattleArenaRequest")),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum BattleResult {
    #[silkroad(value = 1)]
    Win,
    #[silkroad(value = 2)]
    Lose,
    #[silkroad(value = 3)]
    Draw,
}

/// Type 5 uses its own layout after 09, unlike normal arena coins (00DF57D0).
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum ArenaPayout {
    #[silkroad(value = 0)]
    Random { result: BattleResult, coins: u8, skill_exp: u32 },
    #[silkroad(value = 1)]
    Party { result: BattleResult, coins: u8, skill_exp: u32 },
    #[silkroad(value = 2)]
    Guild { result: BattleResult, coins: u8, skill_exp: u32 },
    #[silkroad(value = 3)]
    Job { result: BattleResult, coins: u8, skill_exp: u32 },
    #[silkroad(value = 5)]
    Styria { result: BattleResult, job_exp: u32, stones: u8, magic: u8, reinforcement: u8 },
}

/// Reader 00DF57D0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x34d2)]
pub enum BattleArenaEvent {
    #[silkroad(value = 0)]
    RegistrationOpen { kind: ArenaType, rules: u16 },
    #[silkroad(value = 3)]
    RegistrationEnded { kind: ArenaType, rules: u16 },
    /// Sets type and team for the windows of the match.
    #[silkroad(value = 4)]
    Entered { kind: ArenaType, team: u8 },
    /// Says that the arena has ended. The client drops its whole match with it:
    /// the score, the list of the best, the result and the timer (0086A020,
    /// 006DAC60). Nothing else removes them, not even a loading screen.
    #[silkroad(value = 5)]
    Left { kind: ArenaType },
    /// The timer runs for `total_ms`.
    #[silkroad(value = 8)]
    Started { total_ms: u32, elapsed_ms: u32 },
    /// Opens the result window.
    #[silkroad(value = 9)]
    Finished(ArenaPayout),
    #[silkroad(value = 0x0d)]
    FiveMinutesLeft { kind: ArenaType, rules: u16 },
    #[silkroad(value = 0x0e)]
    OneMinuteLeft { kind: ArenaType, rules: u16 },
    /// Greets a player who enters the game while registration is open.
    #[silkroad(value = 0x0f)]
    RegistrationRunning { kind: ArenaType, rules: u16 },
    #[silkroad(value = 0xff)]
    Notice(BattleArenaNotice),
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct RankRow {
    /// 1 shows the red dragon, anything else the blue tiger (00E3DC20).
    pub team: u8,
    pub name: String,
    pub score: u32,
}

/// Rows of the rank window. The reader takes no more.
pub const RANK_ROWS: usize = 5;

/// Reader 00DEF3F0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum BattleArenaNotice {
    /// Action 2 is "cancelled", anything else "registered".
    #[silkroad(value = 0)]
    Registration { action: u8, kind: ArenaType },
    #[silkroad(value = 2)]
    AlreadyRegistered { kind: ArenaType },
    #[silkroad(value = 3)]
    NotRegistered,
    #[silkroad(value = 4)]
    Closed,
    #[silkroad(value = 5)]
    Level,
    #[silkroad(value = 6)]
    TooFewPlayers { kind: ArenaType },
    #[silkroad(value = 8)]
    EntryFailed { kind: ArenaType },
    #[silkroad(value = 9)]
    Conditions,
    #[silkroad(value = 0x0a)]
    Situation,
    #[silkroad(value = 0x0b)]
    Party,
    /// "You are not in a guild."
    #[silkroad(value = 0x0c)]
    NoGuild,
    #[silkroad(value = 0x0d)]
    JobOutfit,
    #[silkroad(value = 0x40)]
    PointsGained { points: u32 },
    #[silkroad(value = 0x41)]
    /// Blue comes first (00E41930): the first number stands beside the tiger.
    Score { blue: u32, red: u32, rows: Vec<RankRow> },
    /// To the team of the player who has the flag now.
    #[silkroad(value = 0x80)]
    FlagTaken { name: String },
    /// To the other team.
    #[silkroad(value = 0x81)]
    FlagLost,
    /// A bar of five seconds over the own character (00A12B80).
    #[silkroad(value = 0x82)]
    Busy,
    #[silkroad(value = 0x83)]
    FlagDropped,
    /// 0 is the red team, anything else the blue one.
    #[silkroad(value = 0x84)]
    FlagPlaced { team: u8, name: String },
    /// Another player is taking the flag.
    #[silkroad(value = 0x85)]
    TakingElsewhere,
    /// Another player is placing a flag.
    #[silkroad(value = 0x86)]
    PlacingElsewhere,
    #[silkroad(value = 0x89)]
    HasFlag,
    #[silkroad(value = 0x94)]
    Opening { uid: u32 },
    /// Restores timer and windows after the client loaded again.
    #[silkroad(value = 0xf0)]
    State { total_ms: u32, elapsed_ms: u32, kind: ArenaType, team: u8 },
    #[silkroad(value = 0xf1)]
    MovingSoon { kind: ArenaType },
}

impl BattleArenaNotice {
    pub const REGISTERED: u8 = 1;
    pub const CANCELLED: u8 = 2;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<BattleArenaRequest>().register_outgoing::<BattleArenaEvent>()
}
