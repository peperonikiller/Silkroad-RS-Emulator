//! Survival arena in iSRO 1.696. Every layout names the client function that
//! writes or reads it. A string is a byte string with a u16 length.
//! See docs/systems/survival-arena.md for the parts that the server does not use.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Opens the menu of `NPC_SURVIVAL_ARENA_MANAGER` with its own entries.
pub const NPC_MENU_BIT_SURVIVAL_ARENA: u8 = 0x37;

pub const PARTY: u8 = 0;
pub const SOLO: u8 = 1;

/// Writers 00D2F24F and 00E2C4A9. Actions: 1 join, 2 cancel, 4 of menu entry
/// 0x61 with an unknown purpose. Kind is `PARTY` or `SOLO`. `matching` is 0 to
/// 2: four, eight or sixteen against as many, or the last one, two or four.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7604)]
pub struct SurvivalRequest {
    pub action: u8,
    pub kind: u8,
    pub matching: u8,
}

impl SurvivalRequest {
    pub const JOIN: u8 = 1;
    pub const CANCEL: u8 = 2;
}

/// Reader 00E0D170. Action 3 says that a found match was called off.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb604)]
pub enum SurvivalReply {
    #[silkroad(value = 1)]
    Join(JoinResult),
    #[silkroad(value = 2)]
    Cancel(CancelResult),
    /// `error` must be `EntryCancelled`. The other codes carry more fields.
    #[silkroad(value = 3)]
    CalledOff { kind: u8, matching: u8, error: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum JoinResult {
    /// Only this reply tells the client its kind (006D7490), so everybody who
    /// takes part needs it. `waiting` counts the registered players. The icon
    /// shows it for a solo match (00CD5860), and 0 has a text of its own.
    #[silkroad(value = 1)]
    Success { kind: u8, matching: u8, running: u8, waiting: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum CancelResult {
    #[silkroad(value = 1)]
    Success { kind: u8, matching: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Texts of category 0x28 (table 00CE0144).
pub mod codes {
    pub const LEVEL: u16 = 0xc403;
    pub const SITUATION: u16 = 0xc404;
    pub const NOT_OPEN: u16 = 0xc405;
    pub const NEED_LEADER: u16 = 0xc407;
    pub const NO_RESULT: u16 = 0xc408;
    pub const DEAD: u16 = 0xc40b;
    pub const JOB_OUTFIT: u16 = 0xc40c;
    pub const RIDING: u16 = 0xc40e;
    pub const TRADING: u16 = 0xc40f;
    /// Entry called off, register again.
    pub const ENTRY_CANCELLED: u16 = 0xc410;
    pub const NO_PARTY: u16 = 0xc417;
    pub const PARTY_SIZE: u16 = 0xc419;
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct CoinRow {
    pub item: u32,
    pub amount: u8,
}

/// At most one row.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct Coins {
    pub rows: Vec<CoinRow>,
}

/// Games of the character so far.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct Tally {
    pub wins: u16,
    pub draws: u16,
    pub losses: u16,
}

/// Reader 00E0B4C0. Codes 0x0e and 0x12 have two shapes. The client chooses
/// by the kind that it is registered for, so this cannot be read back.
#[derive(Clone, Debug, Serialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3604)]
pub enum SurvivalEvent {
    /// The client shows whole minutes.
    #[silkroad(value = 3)]
    OpensIn { kind: u8, seconds: u32 },
    #[silkroad(value = 4)]
    Opened { kind: u8 },
    #[silkroad(value = 5)]
    Closed { kind: u8 },
    /// The fight begins and the timer runs.
    #[silkroad(value = 0x0b)]
    Fight(FightStart),
    #[silkroad(value = 0x0c)]
    Result(SurvivalResult),
    /// Everybody hears of a death.
    #[silkroad(value = 0x0e)]
    Fallen {
        entity: u32,
        name: String,
        /// The reached place. Only the fallen player of a solo match reads it.
        #[silkroad(size = 0)]
        rank: Option<u8>,
    },
    /// `running` is 1 while the arena is open. It does not set the kind of the
    /// client, so the server sends [`JoinResult::Success`] instead.
    #[silkroad(value = 0x11)]
    Registered { kind: u8, matching: u8, running: u8, waiting: u8 },
    #[silkroad(value = 0x12)]
    Standing(Standing),
    #[silkroad(value = 0x13)]
    RoundWinner { team: u8 },
    /// Entered the safe place. The client starts a timer of 60 seconds.
    #[silkroad(value = 0x14)]
    Waiting { team: u8 },
    #[silkroad(value = 0x15)]
    Timer { unknown: u8, millis: u32 },
    /// Clears the state of a match or a registration.
    #[silkroad(value = 0x17)]
    Reset,
    #[silkroad(value = 0x18)]
    MovingIn { seconds: u8 },
}

/// Handler 00E0D8F0. "The arena is in progress", for somebody who did not
/// see it open. The client only shows the text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3607)]
pub struct SurvivalInProgress {
    pub kind: u8,
}

impl SurvivalEvent {
    /// `RoundWinner` for a round that both teams lose.
    pub const NOBODY: u8 = 0xff;
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum FightStart {
    #[silkroad(value = 0)]
    Party { team: u8, seconds: u32 },
    #[silkroad(value = 1)]
    Solo { seconds: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum SurvivalResult {
    #[silkroad(value = 0)]
    Party {
        /// 0 won, 1 draw, 2 lost.
        result: u8,
        /// Rounds won by red and by blue.
        rounds: [u8; 2],
        coins: Option<Coins>,
        tally: Tally,
    },
    #[silkroad(value = 1)]
    Solo {
        /// 0 won, 1 draw, 2 lost (00E2DC50).
        result: u8,
        coins: Option<Coins>,
        /// 0 shows the place that the client learned from the own death.
        rank: u8,
        tally: Tally,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Red, then blue.
    Party { round: u8, wins: [u8; 2], survivors: [u8; 2] },
    Solo { survivors: u8 },
}

impl ByteSize for Standing {
    fn byte_size(&self) -> usize {
        match self {
            Self::Party { .. } => 7,
            Self::Solo { .. } => 1,
        }
    }
}

impl Serialize for Standing {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        match *self {
            Self::Party { round, wins, survivors } => {
                round.write_to(writer, ctx)?;
                for (team, (wins, survivors)) in (0u8..).zip(wins.into_iter().zip(survivors)) {
                    team.write_to(writer, ctx)?;
                    wins.write_to(writer, ctx)?;
                    survivors.write_to(writer, ctx)?;
                }
                Ok(())
            },
            Self::Solo { survivors } => survivors.write_to(writer, ctx),
        }
    }
}

/// Writer 00E318A0. `kind` is `PARTY` or `SOLO`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7605)]
pub enum RankingRequest {
    #[silkroad(value = 1)]
    Current { kind: u8 },
    #[silkroad(value = 2)]
    Season { season: u16, kind: u8 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct MatchingTally {
    /// 0 to 2.
    pub matching: u8,
    pub tally: Tally,
}

/// Row reader 00E309B0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct RankingRow {
    pub rank: u16,
    pub character: u32,
    pub name: String,
    pub total: Tally,
    /// Percent of won games.
    pub rate: u8,
    /// At most three.
    pub parts: Vec<MatchingTally>,
}

/// Row reader 00E307D0. The client fills in its own name.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct OwnRow {
    pub rank: u16,
    pub total: Tally,
    pub rate: u8,
    pub parts: Vec<MatchingTally>,
}

/// Reader 00E0DA60.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb605)]
pub enum RankingReply {
    #[silkroad(value = 1)]
    Current { kind: u8, result: RankingRows },
    #[silkroad(value = 2)]
    Season { season: u16, kind: u8, result: RankingRows },
    #[silkroad(value = 3)]
    Own { kind: u8, result: OwnRanking },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum RankingRows {
    #[silkroad(value = 1)]
    Success { rows: Vec<RankingRow> },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum OwnRanking {
    /// `games` is shown as "x / 40" with the wins, draws and losses after it.
    #[silkroad(value = 1)]
    Success { row: OwnRow, games: u8, counted: Tally },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<SurvivalRequest>()
        .register_incoming::<RankingRequest>()
        .register_outgoing::<SurvivalReply>()
        .register_outgoing::<SurvivalEvent>()
        .register_outgoing::<SurvivalInProgress>()
        .register_outgoing::<RankingReply>()
}
