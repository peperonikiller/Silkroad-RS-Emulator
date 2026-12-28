//! "Capture the Flag" in iSRO 1.696, the event of So-Ok. The flag rule of the
//! battle arena has packets of its own in `battle_arena`.
//! See docs/systems/capture-the-flag.md for the codes that the server does not use.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Values of `StandardNpcTargetMenu::flag_war` (00D20A70).
pub const MENU_REGISTER: u8 = 1;
pub const MENU_CANCEL: u8 = 2;

/// Writer 00D2E18E. The same request registers and cancels.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x74b2)]
pub struct FlagRegistration;

/// Reader 007695D0. In every `team`, 0 is red and 1 is blue, as in the spawn.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x34b1)]
pub enum FlagEvent {
    #[silkroad(value = 2)]
    TenMinutesLeft,
    #[silkroad(value = 4)]
    Started,
    /// Hides the timer.
    #[silkroad(value = 5)]
    HideTimer,
    #[silkroad(value = 9)]
    Ended,
    /// A bar of five seconds over this player (00A12B80). It must be a player
    /// that the client knows, anything else ends the client.
    #[silkroad(value = 0x0a)]
    Busy { player: u32 },
    #[silkroad(value = 0x0d)]
    FiveMinutesLeft,
    #[silkroad(value = 0x0e)]
    OneMinuteLeft,
    #[silkroad(value = 0xff)]
    Notice(FlagNotice),
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum FlagNotice {
    /// The client remembers by itself whether it asked to register or to cancel.
    #[silkroad(value = 0)]
    Registration,
    #[silkroad(value = 4)]
    Closed,
    #[silkroad(value = 5)]
    Level,
    #[silkroad(value = 6)]
    TooFewPlayers,
    #[silkroad(value = 8)]
    DoorLocked,
    /// To the team of the player who has the flag now.
    #[silkroad(value = 9)]
    FlagTaken { name: String },
    #[silkroad(value = 0x0a)]
    FlagLost,
    /// Only the client of a player of this team shows it.
    #[silkroad(value = 0x0b)]
    KeyTaken { player: u32, team: u8, name: String },
    /// Shows the timer of 20 minutes.
    #[silkroad(value = 0x0e)]
    Timer { elapsed_ms: u32 },
    #[silkroad(value = 0x0f)]
    FlagDropped,
    #[silkroad(value = 0x10)]
    FlagPlaced { team: u8, name: String },
    #[silkroad(value = 0x11)]
    Won,
    #[silkroad(value = 0x12)]
    TakenElsewhere,
    /// "You cannot enter, or request to enter" with the list of reasons.
    #[silkroad(value = 0x15)]
    Situation,
    #[silkroad(value = 0x16)]
    Lost,
    #[silkroad(value = 0x17)]
    Draw,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<FlagRegistration>().register_outgoing::<FlagEvent>()
}
