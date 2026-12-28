//! Copies of a map in iSRO 1.696: calling the party into a dungeon, the
//! Battlefield of Infinity and the Dungeon of Vicious Shadows.
//! Every layout names the client function that writes or reads it.
//! A string is a byte string with a u16 length.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// NPC menu bits of B045 (00D16A90): bit, then the menu entry that it adds.
pub mod menu {
    /// Entry 3D, "Summon Party member".
    pub const CALL_PARTY: u8 = 0x26;
    /// Entry 3E, "Exit Dungeon".
    pub const LEAVE: u8 = 0x28;
    /// Entry 51 opens the choice of a battlefield, which ends in an ordinary 705A.
    pub const BATTLEFIELDS: u8 = 0x34;
    /// Entry 53, "Begin battle".
    pub const BEGIN_BATTLE: u8 = 0x35;
    /// The question "Transform into [name]?" of a Morph Stone. A yes sends 759D.
    pub const TRANSFORM: u8 = 0x36;
    /// The three entries of the Dungeon of Vicious Shadows: start, release and return to the town.
    pub const START_SHADOWS: u8 = 0x3b;
    pub const RELEASE_SHADOW: u8 = 0x3c;
    pub const LEAVE_SHADOWS: u8 = 0x3d;
}

/// Writer 00D48EF0. Asks for the window with the party members.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7519)]
pub struct CallListRequest {
    pub npc: u32,
}

/// The client aborts on any other state.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum CallState {
    #[silkroad(value = 1)]
    Inside,
    /// The only state that enables the button.
    #[silkroad(value = 2)]
    Possible,
    #[silkroad(value = 3)]
    Impossible,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct CallRow {
    /// Unique ID as in the party list.
    pub member: u32,
    pub state: CallState,
    /// Of the member. The window has a column for it.
    pub level: u8,
    pub minutes_left: u16,
}

/// Reader 00E0B0D0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb519)]
pub enum CallListReply {
    #[silkroad(value = 1)]
    Rows(#[silkroad(size = 1)] Vec<CallRow>),
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// Writer 00D48FA0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x751a)]
pub struct CallRequest {
    pub member: u32,
}

/// Reader 00E054B0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb51a)]
pub enum CallReply {
    #[silkroad(value = 1)]
    Sent,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// Reader 00E05510. Same opcode as the request, sent by the server without a
/// question before it. The box closes itself after 20 seconds.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x751a)]
pub struct CallQuestion {
    /// Comes back in the answer.
    pub call: u32,
    /// Read and kept, but no use of these two was found.
    pub unknown: [u32; 2],
    pub leader: String,
}

/// Writer 00D3C2F0, called by the box 00F59130.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x751c)]
pub struct CallAnswer {
    pub call: u32,
    /// Probably the ID of the sender. Do not rely on it.
    pub unknown: u32,
    pub accepted: u8,
}

/// Reader 00DF8620. Other first bytes read nothing.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb51c)]
pub enum CallAnswerReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// Writer 00D491B0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x751d)]
pub struct LeaveDungeonRequest {
    pub npc: u32,
}

/// Reader 00E0DE00.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb51d)]
pub enum LeaveDungeonReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// Battlefield of Infinity. Writers 00D2EC4F and 00866CB9. No writer of 2 was found.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7588)]
pub enum BattlefieldRequest {
    #[silkroad(value = 1)]
    Begin,
    #[silkroad(value = 3)]
    Return { npc: u32 },
}

/// Reader 00E0A760.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb588)]
pub struct BattlefieldReply {
    /// First byte of the request.
    pub kind: u8,
    pub result: BattlefieldResult,
}

impl BattlefieldReply {
    pub const BEGIN: u8 = 1;
    pub const RETURN: u8 = 3;

    pub fn success(kind: u8) -> Self {
        Self { kind, result: BattlefieldResult::Success }
    }

    pub fn failure(kind: u8, code: u16) -> Self {
        Self { kind, result: BattlefieldResult::Failure { code } }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum BattlefieldResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// Reader 00E0A7D0. The client reads the first byte and does not use it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3592)]
pub struct BattlefieldNotice {
    pub unused: u8,
    pub news: BattlefieldNews,
}

impl BattlefieldNotice {
    pub fn new(news: BattlefieldNews) -> Self {
        Self { unused: 0, news }
    }
}

/// The client knows two more: 43 removes the skill bar of a transformation, as 320E does, and 44
/// plays the sound and the effect of a repair on the treasure box (type 1/2/7) that is in sight.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum BattlefieldNews {
    /// "Battle began."
    #[silkroad(value = 0x40)]
    Began,
    /// "STAGE %d" with a sound.
    #[silkroad(value = 0x41)]
    Wave { number: u8 },
    #[silkroad(value = 0x42)]
    Ended(BattlefieldEnd),
    /// "You cannot modify party information here."
    #[silkroad(value = 0x45)]
    PartyIsFixed,
    /// "You have [%d] time(s) of chance to enter the dungeon today. You will be moved to the town if
    /// you don't begin the battle in 5 minutes after entering the dungeon."
    #[silkroad(value = 0x46)]
    EntriesLeft { entries: u8 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum BattlefieldEnd {
    /// "Mission Completed", and the town follows in 3 minutes.
    #[silkroad(value = 1)]
    Won,
    /// "Mission Failed", because the Guardian Stone fell. The town follows in 10 seconds.
    #[silkroad(value = 2)]
    StoneFell,
    /// Nobody began the battle within 5 minutes.
    #[silkroad(value = 3)]
    NeverBegan,
}

/// Dungeon of Vicious Shadows. Writers 00D2F365, 00D2F403 and 00866E6D.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x766a)]
pub enum ShadowsRequest {
    #[silkroad(value = 1)]
    Start,
    /// Reference ID of the sealing stone, not its unique ID.
    #[silkroad(value = 2)]
    Release { stone: u32 },
    #[silkroad(value = 3)]
    Leave,
}

/// Reader 00E05DE0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb66a)]
pub struct ShadowsReply {
    /// First byte of the request.
    pub kind: u8,
    pub result: BattlefieldResult,
}

impl ShadowsReply {
    pub const START: u8 = 1;
    pub const RELEASE: u8 = 2;
    pub const LEAVE: u8 = 3;

    pub fn success(kind: u8) -> Self {
        Self { kind, result: BattlefieldResult::Success }
    }

    pub fn failure(kind: u8, code: u16) -> Self {
        Self { kind, result: BattlefieldResult::Failure { code } }
    }
}

/// Reader 00E05E70.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x366a)]
pub enum ShadowsNotice {
    /// Opens the window. `seconds` is the time of play, also before the start: the client counts
    /// down from it when `Started` comes.
    #[silkroad(value = 0x11)]
    State { seconds: u32, running: u8, max_releases: u8, released: u8 },
    #[silkroad(value = 0x12)]
    StartsIn { minutes: u32 },
    #[silkroad(value = 0x13)]
    Started,
    /// "After five seconds, %s will appear by %s". The client looks the monster up by its
    /// reference (008FD0B0) and adds one to its own count of releases (0102B280).
    #[silkroad(value = 0x14)]
    Released { player: String, monster: u32 },
    /// Sets the time that is left (0102B930).
    #[silkroad(value = 0x15)]
    ClosesInSeconds { seconds: u32 },
    #[silkroad(value = 0x16)]
    ClosesIn { minutes: u32 },
    /// Removes the window (0086A240). Without a window it does nothing.
    #[silkroad(value = 0x17)]
    Closed,
    /// Nobody can leave the party inside.
    #[silkroad(value = 0x21)]
    CannotLeaveParty,
    /// Nobody can be put out of the party inside.
    #[silkroad(value = 0x22)]
    CannotDismiss,
}

/// Texts of 00CD6ED0. The category belongs to the message that carries the code.
pub mod codes {
    /// Category 21 (B51A).
    pub mod call {
        pub const BUSY: u16 = 0x1c0b;
        pub const FULL: u16 = 0x1c25;
        pub const LEVEL: u16 = 0x1c2c;
        pub const JOB_OUTFIT: u16 = 0x1c2e;
        pub const RIDING: u16 = 0x1c30;
        pub const DEAD: u16 = 0x1c36;
        pub const NOT_IN_TOWN: u16 = 0x1c37;
        /// "The summoning request is currently pending."
        pub const PENDING: u16 = 0x1c3a;
    }

    /// Category 0D (B05A, B519 and B51C).
    pub mod enter {
        /// "The object is too far."
        pub const TOO_FAR: u16 = 4;
        pub const BUSY: u16 = 0x1c0b;
        /// "Entering opportunity meets the max. Therefore unable to move."
        pub const TOMB_ENTRIES_USED: u16 = 0x1c27;
        /// "Party master has not move or difficulty does not match party masters choice."
        pub const LEADER_CHOOSES: u16 = 0x1c28;
        /// "Party over 2 members are able to enter."
        pub const PARTY_OF_TWO: u16 = 0x1c2a;
        /// "Unable to create instance dungeon now. Try later."
        pub const UNAVAILABLE: u16 = 0x1c29;
        pub const FULL: u16 = 0x1c25;
        /// The job outfit is not allowed.
        pub const JOB_OUTFIT: u16 = 0x1c2b;
        pub const LEVEL: u16 = 0x1c2c;
        pub const RIDING: u16 = 0x1c30;
        /// "Dimensions Holes can only be used in a party."
        pub const HOLE_NEEDS_PARTY: u16 = 0x1c33;
        /// "Only party leader has this option."
        pub const NOT_LEADER: u16 = 0x1c34;
        /// "You already belong to another instance dungeon and cannot enter."
        pub const ELSEWHERE: u16 = 0x1c35;
        pub const DEAD: u16 = 0x1c36;
        /// "Can be used within town only."
        pub const NOT_IN_TOWN: u16 = 0x1c37;
        /// "You cannot re-enter a dungeon. If you have Entry Remaining count left, ..."
        pub const NO_ENTRY_LEFT: u16 = 0x1c3c;
        /// "... you must enable EXP Share and Auto Item Share."
        pub const PARTY_MUST_SHARE: u16 = 0x1c3d;
        /// "Cannot enter the dungeon in the party status."
        pub const PARTY_NOT_ALLOWED: u16 = 0x1c42;
        /// "Cannot enter because you don't have an entrance ticket."
        pub const NO_TICKET: u16 = 0x1c44;
        /// "It is a completed dungeon."
        pub const OVER: u16 = 0x1c45;
    }

    /// B04C for a Dimension Hole (00CDE110).
    pub mod hole {
        pub const INVALID_ITEM: u16 = 0x1803;
        pub const BUSY: u16 = 0x181e;
        /// "Can be used within town only."
        pub const NOT_IN_TOWN: u16 = 0x184b;
        /// "Only party leader has this option."
        pub const NOT_LEADER: u16 = 0x184f;
        /// The required level is not reached.
        pub const LEVEL: u16 = 0x1851;
        /// "Unable to create instance dungeon now. Try later."
        pub const UNAVAILABLE: u16 = 0x1852;
        /// "Still have time to reuse the item."
        pub const TOO_EARLY: u16 = 0x185b;
        pub const DEAD: u16 = 0x1889;
        /// "Do not meet requirement."
        pub const UNFIT: u16 = 0xb406;
        /// "Dimensions Holes can only be used in a party."
        pub const NO_PARTY: u16 = 0xc006;
    }

    /// Category 27 (B588).
    pub mod battlefield {
        pub const NOT_LEADER: u16 = 0xbc08;
        pub const ALREADY_STARTED: u16 = 0xbc0c;
        pub const NOBODY_INSIDE: u16 = 0xbc0e;
    }

    /// B66A (0102BA80).
    pub mod shadows {
        /// Only possible inside the dungeon.
        pub const NOT_INSIDE: u16 = 0xd406;
        pub const NO_WORLD: u16 = 0xd407;
        pub const NO_MONSTER: u16 = 0xd408;
        pub const CANNOT_START: u16 = 0xd409;
        pub const NOT_PLAYING: u16 = 0xd40a;
        pub const NO_RELEASE_LEFT: u16 = 0xd40b;
    }
}

/// A yes to a Morph Stone. It names nothing, so the selected NPC counts.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x759D)]
pub struct MorphRequest;

/// A player gets a new look, and its own client the skills that go with it (00DF88A0). It replaces
/// 3207 for that player. The bar shows the skills from the second one on, at most eleven.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x320D)]
pub struct FormTaken {
    pub entity: u32,
    pub look: crate::world::Look,
    pub skills: Vec<u32>,
}

/// Brings the ordinary skill bar back (00DF87C0).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x320E)]
pub struct FormEnded;

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<CallListRequest>()
        .register_incoming::<CallRequest>()
        .register_incoming::<CallAnswer>()
        .register_incoming::<LeaveDungeonRequest>()
        .register_incoming::<BattlefieldRequest>()
        .register_incoming::<ShadowsRequest>()
        .register_incoming::<MorphRequest>()
        .register_outgoing::<CallListReply>()
        .register_outgoing::<CallReply>()
        .register_outgoing::<CallQuestion>()
        .register_outgoing::<CallAnswerReply>()
        .register_outgoing::<LeaveDungeonReply>()
        .register_outgoing::<BattlefieldReply>()
        .register_outgoing::<BattlefieldNotice>()
        .register_outgoing::<ShadowsReply>()
        .register_outgoing::<ShadowsNotice>()
        .register_outgoing::<FormTaken>()
        .register_outgoing::<FormEnded>()
}
