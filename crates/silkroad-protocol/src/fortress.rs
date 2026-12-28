//! Fortresses in iSRO 1.696: the list of owners, returning to the own fortress,
//! the tax window, the application for the war and its news. docs/systems/fortress-war.md has every other layout.
//! Each layout names the client function that writes or reads it.
use crate::guild_events::HistoryRow;
use bytes::BytesMut;
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Bits of B045. 00D27880 turns each into a menu entry, whose number is another one.
/// "Structure management" of the battle aide, entry 32.
pub const NPC_MENU_BIT_AIDE: u8 = 0x17;
/// "Management" of the fortress manager, entry 33.
pub const NPC_MENU_BIT_MANAGER: u8 = 0x15;
/// "Fortress war application" of the officials in the towns, entry 34.
pub const NPC_MENU_BIT_OFFICIAL: u8 = 0x16;
/// The gate pulleys, entry 35. The state of the gate follows the bits (00DC6EC1).
pub const NPC_MENU_BIT_PULLEY: u8 = 0x1d;
/// "Item production" of the smith, entry 36.
pub const NPC_MENU_BIT_SMITH: u8 = 0x18;
/// The way out of the Cave of Discipline, entry 42.
pub const NPC_MENU_BIT_LEAVE_CAVE: u8 = 0x27;
/// Bits of `FortressNews::List::state` for the war and the time of application.
pub const WAR_PERIOD: u8 = 1;
pub const APPLICATION_PERIOD: u8 = 2;
/// Bit of `FortressNews::List::state` for the time in which taxes can be managed.
pub const TAX_PERIOD: u8 = 4;

/// Writer 00D3F980.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x705d)]
pub struct FortressReturn {
    pub fortress: u32,
}

/// Reader 00DEB1C0. The client asserts on any other first byte, so there is no
/// reply for a success. The teleport follows instead.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb05d)]
pub enum FortressReturnReply {
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D3F1E0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x705e)]
pub struct ManageRequest {
    /// Unique ID of the manager. For `Dismiss` and `Remove` it is the target.
    pub npc: u32,
    pub action: Manage,
}

/// The side of an application (00B164C4). An ally of the owner defends.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum WarSide {
    #[silkroad(value = 0)]
    Siege,
    #[silkroad(value = 1)]
    Defence,
}

/// What the menus of the manager, the official and the pulley can send.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum Manage {
    #[silkroad(value = 0)]
    Tax { fortress: u32 },
    #[silkroad(value = 1)]
    SetRate { fortress: u32, rate: i16 },
    #[silkroad(value = 2)]
    Levy { fortress: u32, amount: u64 },
    #[silkroad(value = 3)]
    Employed { fortress: u32 },
    #[silkroad(value = 4)]
    Employ { fortress: u32, npc: u8 },
    #[silkroad(value = 5)]
    Schedule { fortress: u32 },
    /// The window of the official. The only kind without a fortress.
    #[silkroad(value = 6)]
    Applications,
    #[silkroad(value = 7)]
    Apply { fortress: u32, side: WarSide },
    #[silkroad(value = 8)]
    CancelApplication { fortress: u32, side: WarSide },
    /// `branch` chooses the kind of a tower that is still a guard tower.
    #[silkroad(value = 0x0b)]
    Upgrade { fortress: u32, structure: u32, branch: u8 },
    #[silkroad(value = 0x0c)]
    Repair { fortress: u32, structure: u32 },
    /// What the smith makes now. The trainer has the same four as 11 to 14, but the
    /// shipped goods have nothing to train, so the client never offers them.
    #[silkroad(value = 0x0d)]
    Goods { fortress: u32 },
    #[silkroad(value = 0x0e)]
    Produce { fortress: u32, item: u32, count: u16 },
    #[silkroad(value = 0x0f)]
    StopProduction { fortress: u32, item: u32 },
    #[silkroad(value = 0x10)]
    Collect { fortress: u32, item: u32, count: u16 },
    /// The wanted state of the gate.
    #[silkroad(value = 0x15)]
    Gate { fortress: u32, state: u16 },
    /// Lays off the guard that is selected (00CE6156).
    #[silkroad(value = 0x16)]
    Dismiss { fortress: u32 },
    /// Takes away the structure that is selected.
    #[silkroad(value = 0x17)]
    Remove { fortress: u32 },
    /// When each structure can be upgraded again.
    #[silkroad(value = 0x18)]
    StructureTimes { fortress: u32 },
    #[silkroad(value = 0x19)]
    Introduction { fortress: u32 },
    /// The text is written by 00D3B490.
    #[silkroad(value = 0x1a)]
    SetIntroduction {
        fortress: u32,
        #[silkroad(size = 2)]
        text: String,
    },
    #[silkroad(value = 0x1b)]
    Spending { fortress: u32 },
    #[silkroad(value = 0x1c)]
    Bless { fortress: u32, buff: u32 },
    #[silkroad(value = 0x1d)]
    Cave { fortress: u32 },
    #[silkroad(value = 0x1e)]
    OpenCave { fortress: u32 },
    #[silkroad(value = 0x1f)]
    EnterCave { fortress: u32 },
    /// From the NPC in the cave. The client writes the number of the last manager's window here,
    /// so it says nothing.
    #[silkroad(value = 0x20)]
    LeaveCave { stale: u32 },
}

impl Manage {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Tax { .. } => 0,
            Self::SetRate { .. } => 1,
            Self::Levy { .. } => 2,
            Self::Employed { .. } => 3,
            Self::Employ { .. } => 4,
            Self::Schedule { .. } => 5,
            Self::Applications => 6,
            Self::Apply { .. } => 7,
            Self::CancelApplication { .. } => 8,
            Self::Upgrade { .. } => 0x0b,
            Self::Repair { .. } => 0x0c,
            Self::Goods { .. } => 0x0d,
            Self::Produce { .. } => 0x0e,
            Self::StopProduction { .. } => 0x0f,
            Self::Collect { .. } => 0x10,
            Self::Gate { .. } => 0x15,
            Self::Dismiss { .. } => 0x16,
            Self::Remove { .. } => 0x17,
            Self::StructureTimes { .. } => 0x18,
            Self::Introduction { .. } => 0x19,
            Self::SetIntroduction { .. } => 0x1a,
            Self::Spending { .. } => 0x1b,
            Self::Bless { .. } => 0x1c,
            Self::Cave { .. } => 0x1d,
            Self::OpenCave { .. } => 0x1e,
            Self::EnterCave { .. } => 0x1f,
            Self::LeaveCave { .. } => 0x20,
        }
    }

    /// `None` for `Applications` and `LeaveCave`.
    pub fn fortress(&self) -> Option<u32> {
        Some(match *self {
            Self::Applications | Self::LeaveCave { .. } => return None,
            Self::Tax { fortress }
            | Self::SetRate { fortress, .. }
            | Self::Levy { fortress, .. }
            | Self::Employed { fortress }
            | Self::Employ { fortress, .. }
            | Self::Schedule { fortress }
            | Self::Apply { fortress, .. }
            | Self::CancelApplication { fortress, .. }
            | Self::Upgrade { fortress, .. }
            | Self::Repair { fortress, .. }
            | Self::Goods { fortress }
            | Self::Produce { fortress, .. }
            | Self::StopProduction { fortress, .. }
            | Self::Collect { fortress, .. }
            | Self::Gate { fortress, .. }
            | Self::Dismiss { fortress }
            | Self::Remove { fortress }
            | Self::StructureTimes { fortress }
            | Self::Introduction { fortress }
            | Self::SetIntroduction { fortress, .. }
            | Self::Spending { fortress }
            | Self::Bless { fortress, .. }
            | Self::Cave { fortress }
            | Self::OpenCave { fortress }
            | Self::EnterCave { fortress } => fortress,
        })
    }
}

/// A moment in the window of the manager (00DA41CE). Sunday is 0.
#[derive(Clone, Copy, Debug, Default, Serialize, ByteSize, PartialEq, Eq)]
pub struct WarDay {
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
}

/// A moment in the window of the official (00DA4371).
#[derive(Clone, Copy, Debug, Default, Serialize, ByteSize, PartialEq, Eq)]
pub struct WarTime {
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// What the smith makes. `remaining` are the seconds until it is finished: the client works
/// out the whole time itself, takes them away from it (00B0B2C0) and counts up (00B09F50).
#[derive(Clone, Copy, Debug, Serialize, ByteSize, PartialEq, Eq)]
pub struct Goods {
    pub item: u32,
    pub count: u16,
    pub finished: bool,
    pub remaining: u64,
}

/// Reader 00DA3E40: u8 kind, u8 result, then the body of that kind.
#[derive(Clone, Debug, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb05e)]
pub enum ManageReply {
    Tax { fortress: u32, rate: i16, income: u64 },
    Rate { rate: i16 },
    Levied { amount: u64 },
    /// Bits of the employed people.
    Employed { mask: u8 },
    /// The same after somebody was employed.
    Hired { mask: u8 },
    Upgraded { fortress: u32, structure: u32, branch: u8 },
    Repaired { fortress: u32, structure: u32, health: u32 },
    Goods { fortress: u32, goods: Option<Goods> },
    ProductionStarted { fortress: u32, item: u32, count: u16, remaining: u64 },
    ProductionStopped { fortress: u32, item: u32 },
    Collected { fortress: u32, item: u32, count: u16 },
    /// The structure and the minutes until its next upgrade (00DA4AE6).
    StructureTimes { fortress: u32, times: Vec<(u32, u32)> },
    Schedule { previous: WarDay, next: WarDay, applied: bool },
    Applications {
        war: [WarTime; 2],
        application: [WarTime; 2],
        /// The fortress that the own guild applied for.
        applied: Option<(u32, WarSide)>,
    },
    Applied { fortress: u32, side: WarSide },
    ApplicationCancelled { fortress: u32, side: WarSide },
    Gate { fortress: u32, structure: u32, state: u16 },
    Introduction { fortress: u32, text: String },
    IntroductionSaved,
    /// Spent guild points. Each row is read like those of B501 (00DA4DB3).
    Spending(Vec<HistoryRow>),
    /// The client says that the blessing was received.
    Blessed,
    /// 00DA5CBD. The window shows 2 minus `created` as the caves that are left. `people` is None
    /// while no cave is open. The client asks for the fee unless this character has paid.
    Cave { created: u8, people: Option<u8>, paid: bool },
    /// 00DA5E20. Closes the window.
    CaveOpened,
    Refused { kind: u8, error: u16 },
}

#[derive(Serialize, ByteSize)]
struct WireIntroduction {
    fortress: u32,
    #[silkroad(size = 2)]
    text: String,
}

impl ByteSize for ManageReply {
    fn byte_size(&self) -> usize {
        2 + match self {
            Self::Tax { .. } => 14,
            Self::Rate { .. } | Self::Refused { .. } => 2,
            Self::Levied { .. } => 8,
            Self::Employed { .. } | Self::Hired { .. } => 1,
            Self::Upgraded { .. } => 9,
            Self::Repaired { .. } => 12,
            Self::Goods { goods, .. } => 5 + goods.map_or(0, |goods| goods.byte_size()),
            Self::ProductionStarted { .. } => 18,
            Self::ProductionStopped { .. } => 8,
            Self::Collected { .. } => 10,
            Self::StructureTimes { times, .. } => 5 + 8 * times.len(),
            Self::Schedule { .. } => 11,
            Self::Applications { applied, .. } => 17 + if applied.is_some() { 5 } else { 0 },
            Self::Applied { .. } | Self::ApplicationCancelled { .. } => 5,
            Self::Gate { .. } => 10,
            Self::Introduction { fortress, text } => {
                WireIntroduction { fortress: *fortress, text: text.clone() }.byte_size()
            },
            Self::IntroductionSaved | Self::Blessed | Self::CaveOpened => 0,
            Self::Cave { people, .. } => 3 + usize::from(people.is_some()),
            Self::Spending(rows) => 1 + rows.iter().map(ByteSize::byte_size).sum::<usize>(),
        }
    }
}

impl Serialize for ManageReply {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        match self {
            Self::Tax { fortress, rate, income } => {
                [0u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                rate.write_to(writer, ctx)?;
                income.write_to(writer, ctx)
            },
            Self::Rate { rate } => {
                [1u8, 1].write_to(writer, ctx)?;
                rate.write_to(writer, ctx)
            },
            Self::Levied { amount } => {
                [2u8, 1].write_to(writer, ctx)?;
                amount.write_to(writer, ctx)
            },
            Self::Employed { mask } => [3u8, 1, *mask].write_to(writer, ctx),
            Self::Hired { mask } => [4u8, 1, *mask].write_to(writer, ctx),
            Self::Upgraded { fortress, structure, branch } => {
                [0x0bu8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                structure.write_to(writer, ctx)?;
                branch.write_to(writer, ctx)
            },
            Self::Repaired { fortress, structure, health } => {
                [0x0cu8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                structure.write_to(writer, ctx)?;
                health.write_to(writer, ctx)
            },
            Self::Goods { fortress, goods } => {
                [0x0du8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                goods.is_some().write_to(writer, ctx)?;
                goods.map_or(Ok(()), |goods| goods.write_to(writer, ctx))
            },
            Self::ProductionStarted { fortress, item, count, remaining } => {
                [0x0eu8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                item.write_to(writer, ctx)?;
                count.write_to(writer, ctx)?;
                remaining.write_to(writer, ctx)
            },
            Self::ProductionStopped { fortress, item } => {
                [0x0fu8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                item.write_to(writer, ctx)
            },
            Self::Collected { fortress, item, count } => {
                [0x10u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                item.write_to(writer, ctx)?;
                count.write_to(writer, ctx)
            },
            Self::StructureTimes { fortress, times } => {
                [0x18u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                (times.len() as u8).write_to(writer, ctx)?;
                times.iter().try_for_each(|(structure, minutes)| {
                    structure.write_to(writer, ctx)?;
                    minutes.write_to(writer, ctx)
                })
            },
            Self::Schedule { previous, next, applied } => {
                [5u8, 1].write_to(writer, ctx)?;
                previous.write_to(writer, ctx)?;
                next.write_to(writer, ctx)?;
                applied.write_to(writer, ctx)
            },
            Self::Applications { war, application, applied } => {
                [6u8, 1].write_to(writer, ctx)?;
                for time in war.iter().chain(application) {
                    time.write_to(writer, ctx)?;
                }
                applied.is_some().write_to(writer, ctx)?;
                let Some((fortress, side)) = applied else { return Ok(()) };
                fortress.write_to(writer, ctx)?;
                side.write_to(writer, ctx)
            },
            Self::Applied { fortress, side } => {
                [7u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                side.write_to(writer, ctx)
            },
            Self::ApplicationCancelled { fortress, side } => {
                [8u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                side.write_to(writer, ctx)
            },
            Self::Gate { fortress, structure, state } => {
                [0x15u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                structure.write_to(writer, ctx)?;
                state.write_to(writer, ctx)
            },
            Self::Introduction { fortress, text } => {
                [0x19u8, 1].write_to(writer, ctx)?;
                WireIntroduction { fortress: *fortress, text: text.clone() }.write_to(writer, ctx)
            },
            Self::IntroductionSaved => [0x1au8, 1].write_to(writer, ctx),
            Self::Blessed => [0x1cu8, 1].write_to(writer, ctx),
            Self::Spending(rows) => {
                [0x1bu8, 1, rows.len() as u8].write_to(writer, ctx)?;
                rows.iter().try_for_each(|row| row.write_to(writer, ctx))
            },
            Self::Cave { created, people, paid } => {
                [0x1du8, 1, *created].write_to(writer, ctx)?;
                people.is_some().write_to(writer, ctx)?;
                people.map_or(Ok(()), |people| people.write_to(writer, ctx))?;
                paid.write_to(writer, ctx)
            },
            Self::CaveOpened => [0x1eu8, 1].write_to(writer, ctx),
            Self::Refused { kind, error } => {
                [*kind, 2].write_to(writer, ctx)?;
                error.write_to(writer, ctx)
            },
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct FortressRow {
    pub fortress: u32,
    /// Empty while nobody owns it.
    pub guild: String,
    pub guild_id: u32,
    pub master: String,
    #[silkroad(size = 2)]
    pub introduction: String,
    pub crest: u32,
    pub alliance: u32,
    pub alliance_crest: u32,
    /// Seconds until the gates open again after a conquest.
    pub entry: Option<u32>,
    /// Seconds until the heart can be attacked.
    pub heart: Option<u32>,
}

/// The rows of eventzonedata.txt where a camp can stand. The client looks at the
/// type of the object there.
pub fn is_camp_place(structure: u32) -> bool {
    matches!(structure, 127..=136 | 172..=179 | 224..=231 | 412..=419)
}

/// What 704C says behind the item for a camp or a barricade (00888955): the
/// fortress and the row of eventzonedata.txt. Without a place nothing follows.
pub fn building_site(extra: &[u8]) -> Option<(u32, u32)> {
    let [a, b, c, d, e, f, g, h] = *extra else { return None };
    Some((u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])))
}

/// What 704C says behind a repair kit (00888B06): the selected structure.
pub fn repaired(extra: &[u8]) -> Option<u32> {
    extra.try_into().ok().map(u32::from_le_bytes)
}

/// What 704C says behind a guard scroll: the fortress, and the region and place
/// where the guard shall stand.
pub fn guard_post(extra: &[u8]) -> Option<(u32, u16, [f32; 3])> {
    let bytes: &[u8; 18] = extra.try_into().ok()?;
    let word = |at: usize| [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    let place = [6, 10, 14].map(|at| f32::from_le_bytes(word(at)));
    let sound = place.iter().all(|value| value.is_finite());
    sound.then(|| (u32::from_le_bytes(word(0)), u16::from_le_bytes([bytes[4], bytes[5]]), place))
}

/// One part of a fortress in `FortressNews::Structures`.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct StructureRow {
    /// Row of eventzonedata.txt.
    pub structure: u32,
    pub ref_id: u32,
    pub health: u32,
    pub state: u16,
    /// The guild of a camp.
    pub guild: Option<String>,
}

/// Who reached a rank (00DE99E7).
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum RankHolder {
    #[silkroad(value = 0)]
    Other { name: String },
    #[silkroad(value = 1)]
    Own,
}

/// Reader 00DE6FF0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x385f)]
pub enum FortressNews {
    #[silkroad(value = 0)]
    List {
        #[silkroad(size = 1)]
        fortresses: Vec<FortressRow>,
        state: u8,
        /// The fortress that the own guild applied for.
        applied: u32,
    },
    /// The war begins in 30 minutes. The numbers in these texts are fixed.
    #[silkroad(value = 1)]
    WarSoon,
    #[silkroad(value = 2)]
    WarBegins,
    #[silkroad(value = 3)]
    WarEndsIn30,
    #[silkroad(value = 4)]
    WarEndsIn20,
    #[silkroad(value = 5)]
    WarEndsIn10,
    #[silkroad(value = 6)]
    WarEnds,
    #[silkroad(value = 7)]
    TaxRate { fortress: u32, rate: i16 },
    /// The client asserts if the fortress was not in the list.
    #[silkroad(value = 8)]
    NewOwner {
        fortress: u32,
        guild: String,
        master: String,
        #[silkroad(size = 2)]
        introduction: String,
        guild_id: u32,
        crest: u32,
        alliance: u32,
        alliance_crest: u32,
    },
    #[silkroad(value = 9)]
    WarEndsIn1,
    /// Every tower fell. The client counts down 180 seconds (00DE8BD8).
    #[silkroad(value = 0x0a)]
    SealBroken { fortress: u32 },
    #[silkroad(value = 0x0b)]
    Structure {
        fortress: u32,
        unique_id: u32,
        structure: u32,
        state: u16,
        /// The guild of a camp (00DE8E69).
        #[silkroad(when = "is_camp_place(structure)")]
        guild: Option<String>,
    },
    #[silkroad(value = 0x0c)]
    Applied { fortress: u32, side: WarSide },
    #[silkroad(value = 0x0d)]
    ApplicationCancelled { fortress: u32, side: WarSide },
    /// Ranks go from 1 to 6 (008FF02A).
    #[silkroad(value = 0x0e)]
    Rank { who: RankHolder, rank: u8 },
    #[silkroad(value = 0x0f)]
    Structures {
        fortress: u32,
        #[silkroad(size = 1)]
        structures: Vec<StructureRow>,
    },
    /// The guilds that defend. Everybody else attacks.
    #[silkroad(value = 0x10)]
    Defenders {
        fortress: u32,
        #[silkroad(size = 1)]
        guilds: Vec<u32>,
    },
    /// 00DE9F77. The client drops the first number. It finds the rank by itself.
    #[silkroad(value = 0x11)]
    Kills { unknown: u32, kills: u32, deaths: u32 },
    /// Bits of the employed people.
    #[silkroad(value = 0x12)]
    Employed { fortress: u32, mask: u8 },
    /// "Cave created" and "closed", texts without a name.
    #[silkroad(value = 0x15)]
    CaveCreated,
    #[silkroad(value = 0x16)]
    CaveClosed,
    #[silkroad(value = 0x1a)]
    Introduction {
        fortress: u32,
        #[silkroad(size = 2)]
        text: String,
    },
    #[silkroad(value = 0x33)]
    ApplicationBegins,
    #[silkroad(value = 0x34)]
    ApplicationEnds,
}

/// Texts of `B05E` (category 0x1c), of the gates (`B05A`) and of `B05D` (0x1d).
pub mod codes {
    pub const NO_FORTRESS: u16 = 0x2806;
    pub const NOT_MASTER: u16 = 0x2807;
    pub const NOT_THIS_PERIOD: u16 = 0x2808;
    pub const ALREADY_EMPLOYED: u16 = 0x2809;
    pub const ALREADY_PRODUCING: u16 = 0x280a;
    pub const NO_GUILD: u16 = 0x280b;
    pub const GUILD_LEVEL: u16 = 0x280c;
    pub const TOO_FEW_MEMBERS: u16 = 0x280d;
    pub const GUILD_POINTS: u16 = 0x280e;
    pub const GOLD: u16 = 0x280f;
    pub const ALREADY_APPLIED: u16 = 0x2810;
    pub const OWNS_FORTRESS: u16 = 0x2811;
    pub const ALLIANCE: u16 = 0x2812;
    pub const NOT_APPLICATION_PERIOD: u16 = 0x2814;
    pub const RATE_NOT_ALLOWED: u16 = 0x2815;
    pub const TOO_MANY_GOODS: u16 = 0x2816;
    pub const NO_PERMISSION: u16 = 0x2817;
    pub const NOT_DURING_WAR: u16 = 0x2818;
    pub const NO_GOODS: u16 = 0x2819;
    pub const GOODS_NOT_FINISHED: u16 = 0x281a;
    pub const TOO_MANY_COLLECTED: u16 = 0x281b;
    pub const GOODS_BAG_FULL: u16 = 0x281c;
    pub const GOODS_NOT_RECEIVED: u16 = 0x281d;
    pub const MAY_NOT_OPERATE: u16 = 0x2827;
    pub const REPAIR_GOLD: u16 = 0x2830;
    pub const UPGRADE_LEVEL: u16 = 0x2833;
    pub const UPGRADE_COST: u16 = 0x2835;
    pub const UPGRADE_TOO_EARLY: u16 = 0x2837;
    pub const NO_APPLICATION: u16 = 0x2813;
    pub const SAME_RATE: u16 = 0x2838;
    pub const WRONG_STATE: u16 = 0x2839;
    pub const INTRODUCTION_TOO_LONG: u16 = 0x283f;
    pub const NO_BLESSING: u16 = 0x2840;
    pub const BLESSING_FAILED: u16 = 0x2841;
    pub const NO_MORE_CAVES: u16 = 0x2843;
    pub const CAVE_EXISTS: u16 = 0x2844;
    pub const CAVE_FAILED: u16 = 0x2845;
    pub const NO_CAVE: u16 = 0x2847;
    /// Dead, in PvP, in a job outfit, riding, in a stall or in a trade.
    pub const CAVE_NOT_ALLOWED: u16 = 0x2848;
    pub const CAVE_FULL: u16 = 0x2849;
    pub const BLESSING_TOO_EARLY: u16 = 0x284a;

    pub const GATE_JOB_UNIFORM: u16 = 0x1c1a;
    pub const GATE_NOT_IN_WAR: u16 = 0x1c1c;
    pub const GATE_NOT_OWNER: u16 = 0x1c1d;
    pub const GATE_FIVE_MINUTES: u16 = 0x1c1e;

    /// `B04C` for the items of a fortress (00CDFB38).
    pub const ITEM_WRONG_PLACE: u16 = 0x18e0;
    pub const ITEM_OUTSIDE: u16 = 0x18e1;
    pub const ITEM_ONLY_IN_WAR: u16 = 0x18e2;
    pub const ITEM_NOT_FOR_DEFENDERS: u16 = 0x18e3;
    pub const ITEM_NOT_FOR_ATTACKERS: u16 = 0x18e4;
    pub const ITEM_NO_FORTRESS: u16 = 0x18e5;
    pub const ITEM_NO_PERMISSION: u16 = 0x18e6;
    pub const ITEM_NO_MORE_STRUCTURES: u16 = 0x18e8;
    pub const ITEM_JOB_UNIFORM: u16 = 0x18e9;
    pub const ITEM_NOT_ALLOWED: u16 = 0x18ea;
    pub const ITEM_WRONG_TARGET: u16 = 0x18ec;
    pub const ITEM_QUOTA: u16 = 0x18ef;
    pub const ITEM_ALREADY_BUILT: u16 = 0x18f1;
    /// "The action is not allowed during the fortress war."
    pub const ITEM_NOT_IN_WAR: u16 = 0x18f2;

    pub const RETURN_JOB_UNIFORM: u16 = 0x7c06;
    pub const RETURN_NO_FORTRESS: u16 = 0x7c07;
    pub const RETURN_NOT_YET: u16 = 0x7c08;
    pub const RETURN_NOT_ALLOWED: u16 = 0x7c09;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<FortressReturn>()
        .register_incoming::<ManageRequest>()
        .register_outgoing::<FortressReturnReply>()
        .register_outgoing::<ManageReply>()
        .register_outgoing::<FortressNews>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn wire<T: Serialize + ByteSize>(value: &T) -> Vec<u8> {
        let mut bytes = BytesMut::new();
        value.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        assert_eq!(value.byte_size(), bytes.len());
        bytes.to_vec()
    }

    fn read<T: Deserialize + Serialize + ByteSize>(bytes: &[u8]) -> T {
        let value = T::read_from(&mut Cursor::new(bytes), &SerdeContext::default()).unwrap();
        assert_eq!(wire(&value), bytes);
        value
    }

    /// 00D3F980 and 00DEB1C0.
    #[test]
    fn return_layouts() {
        assert_eq!(read::<FortressReturn>(&[3, 0, 0, 0]).fortress, 3);
        assert_eq!(wire(&FortressReturnReply::Failure { error: codes::RETURN_NOT_YET }), [2, 0x08, 0x7c]);
    }

    /// 00D3F1E0.
    #[test]
    fn manager_requests() {
        let action = |bytes: &[u8]| {
            let request: ManageRequest = read(&[&[9, 0, 0, 0], bytes].concat());
            let fortress = (!matches!(bytes[0], 6 | 0x20)).then_some(1);
            assert_eq!((request.npc, request.action.kind(), request.action.fortress()), (9, bytes[0], fortress));
            request.action
        };
        action(&[0, 1, 0, 0, 0]);
        assert_eq!(action(&[1, 1, 0, 0, 0, 0xec, 0xff]), Manage::SetRate { fortress: 1, rate: -20 });
        assert_eq!(action(&[2, 1, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0]), Manage::Levy { fortress: 1, amount: 5 });
        action(&[3, 1, 0, 0, 0]);
        action(&[4, 1, 0, 0, 0, 2]);
        action(&[5, 1, 0, 0, 0]);
        assert_eq!(action(&[6]), Manage::Applications);
        assert_eq!(action(&[7, 1, 0, 0, 0, 0]), Manage::Apply { fortress: 1, side: WarSide::Siege });
        assert_eq!(action(&[8, 1, 0, 0, 0, 1]), Manage::CancelApplication { fortress: 1, side: WarSide::Defence });
        assert_eq!(action(&[0x15, 1, 0, 0, 0, 2, 0]), Manage::Gate { fortress: 1, state: 2 });
        // 00B0D9D7, 00CE6156 and 00D2FA0F
        let upgrade = Manage::Upgrade { fortress: 1, structure: 138, branch: 2 };
        assert_eq!(action(&[0x0b, 1, 0, 0, 0, 138, 0, 0, 0, 2]), upgrade);
        assert_eq!(action(&[0x0c, 1, 0, 0, 0, 138, 0, 0, 0]), Manage::Repair { fortress: 1, structure: 138 });
        // 00D3F1E0, the smith
        assert_eq!(action(&[0x0d, 1, 0, 0, 0]), Manage::Goods { fortress: 1 });
        let (item, count) = (19233, 10);
        assert_eq!(action(&[0x0e, 1, 0, 0, 0, 0x21, 0x4b, 0, 0, 10, 0]), Manage::Produce { fortress: 1, item, count });
        assert_eq!(action(&[0x0f, 1, 0, 0, 0, 0x21, 0x4b, 0, 0]), Manage::StopProduction { fortress: 1, item });
        assert_eq!(action(&[0x10, 1, 0, 0, 0, 0x21, 0x4b, 0, 0, 10, 0]), Manage::Collect { fortress: 1, item, count });
        action(&[0x16, 1, 0, 0, 0]);
        action(&[0x17, 1, 0, 0, 0]);
        action(&[0x18, 1, 0, 0, 0]);
        action(&[0x19, 1, 0, 0, 0]);
        assert_eq!(
            action(&[0x1a, 1, 0, 0, 0, 2, 0, b'h', 0, 0xe9, 0]),
            Manage::SetIntroduction { fortress: 1, text: "h\u{e9}".into() }
        );
        action(&[0x1b, 1, 0, 0, 0]);
        action(&[0x1c, 1, 0, 0, 0, 7, 0, 0, 0]);
        action(&[0x1d, 1, 0, 0, 0]);
        action(&[0x1e, 1, 0, 0, 0]);
        action(&[0x1f, 1, 0, 0, 0]);
        assert_eq!(action(&[0x20, 7, 0, 0, 0]), Manage::LeaveCave { stale: 7 });
    }

    /// 00DA3E40.
    #[test]
    fn manager_replies() {
        let tax = ManageReply::Tax { fortress: 1, rate: 10, income: 256 };
        assert_eq!(wire(&tax), [0, 1, 1, 0, 0, 0, 10, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(wire(&ManageReply::Rate { rate: 10 }), [1, 1, 10, 0]);
        assert_eq!(wire(&ManageReply::Levied { amount: 5 }), [2, 1, 5, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(wire(&ManageReply::Employed { mask: 0 }), [3, 1, 0]);
        assert_eq!(wire(&ManageReply::Hired { mask: 1 }), [4, 1, 1]);
        // 00DA51AD
        let upgraded = ManageReply::Upgraded { fortress: 6, structure: 138, branch: 2 };
        assert_eq!(wire(&upgraded), [0x0b, 1, 6, 0, 0, 0, 138, 0, 0, 0, 2]);
        let repaired = ManageReply::Repaired { fortress: 6, structure: 138, health: 258 };
        assert_eq!(wire(&repaired), [0x0c, 1, 6, 0, 0, 0, 138, 0, 0, 0, 2, 1, 0, 0]);
        // 00DA4AE6 to 00DA4BCA
        let times = ManageReply::StructureTimes { fortress: 6, times: vec![(137, 0), (138, 10_080)] };
        assert_eq!(wire(&times), [0x18, 1, 6, 0, 0, 0, 2, 137, 0, 0, 0, 0, 0, 0, 0, 138, 0, 0, 0, 0x60, 0x27, 0, 0]);
        // 00DA5EEC, the smith
        let (fortress, item, count) = (6, 19233, 10);
        assert_eq!(wire(&ManageReply::Goods { fortress, goods: None }), [0x0d, 1, 6, 0, 0, 0, 0]);
        let goods = Some(Goods { item, count, finished: true, remaining: 258 });
        let working = [0x0d, 1, 6, 0, 0, 0, 1, 0x21, 0x4b, 0, 0, 10, 0, 1, 2, 1, 0, 0, 0, 0, 0, 0];
        assert_eq!(wire(&ManageReply::Goods { fortress, goods }), working);
        let started = [0x0e, 1, 6, 0, 0, 0, 0x21, 0x4b, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(wire(&ManageReply::ProductionStarted { fortress, item, count, remaining: 0 }), started);
        let stopped = ManageReply::ProductionStopped { fortress, item };
        assert_eq!(wire(&stopped), [0x0f, 1, 6, 0, 0, 0, 0x21, 0x4b, 0, 0]);
        let collected = ManageReply::Collected { fortress, item, count };
        assert_eq!(wire(&collected), [0x10, 1, 6, 0, 0, 0, 0x21, 0x4b, 0, 0, 10, 0]);
        assert_eq!(wire(&ManageReply::Blessed), [0x1c, 1]);
        let text = ManageReply::Introduction { fortress: 1, text: "h\u{e9}".into() };
        assert_eq!(wire(&text), [0x19, 1, 1, 0, 0, 0, 2, 0, b'h', 0, 0xe9, 0]);
        // 00DA4DB3 to 00DA4E1D
        let row = HistoryRow { time: 3, name: "Ab".into(), points: 500, kind: 6 };
        let spent = [0x1b, 1, 1, 3, 0, 0, 0, 0, 0, 0, 0, 2, 0, b'A', b'b', 0xf4, 1, 0, 0, 6];
        assert_eq!(wire(&ManageReply::Spending(vec![row])), spent);
        assert_eq!(wire(&ManageReply::Spending(vec![])), [0x1b, 1, 0]);
        assert_eq!(wire(&ManageReply::IntroductionSaved), [0x1a, 1]);
        assert_eq!(wire(&ManageReply::Refused { kind: 4, error: codes::NOT_MASTER }), [4, 2, 0x07, 0x28]);
    }

    /// 00DA5CBD and 00DA5E20.
    #[test]
    fn cave_replies() {
        let window = |created, people, paid| wire(&ManageReply::Cave { created, people, paid });
        assert_eq!(window(0, None, false), [0x1d, 1, 0, 0, 0]);
        assert_eq!(window(2, Some(30), true), [0x1d, 1, 2, 1, 30, 1]);
        assert_eq!(wire(&ManageReply::CaveOpened), [0x1e, 1]);
    }

    /// 00DA41CE, 00DA4371, 00DA463E, 00DA467F and 00DA4A50.
    #[test]
    fn war_replies() {
        let day = |day| WarDay { month: 12, day, weekday: 0, hour: 20, minute: 30 };
        let schedule = ManageReply::Schedule { previous: day(20), next: day(27), applied: true };
        assert_eq!(wire(&schedule), [5, 1, 12, 20, 0, 20, 30, 12, 27, 0, 20, 30, 1]);
        let time = |day, hour| WarTime { month: 12, day, hour, minute: 5 };
        let window = |applied| ManageReply::Applications {
            war: [time(27, 20), time(27, 22)],
            application: [time(21, 1), time(27, 19)],
            applied,
        };
        let times = [6, 1, 12, 27, 20, 5, 12, 27, 22, 5, 12, 21, 1, 5, 12, 27, 19, 5];
        assert_eq!(wire(&window(None)), [&times[..], &[0]].concat());
        assert_eq!(wire(&window(Some((6, WarSide::Defence)))), [&times[..], &[1, 6, 0, 0, 0, 1]].concat());
        assert_eq!(wire(&ManageReply::Applied { fortress: 6, side: WarSide::Siege }), [7, 1, 6, 0, 0, 0, 0]);
        let cancelled = ManageReply::ApplicationCancelled { fortress: 6, side: WarSide::Defence };
        assert_eq!(wire(&cancelled), [8, 1, 6, 0, 0, 0, 1]);
        let gate = ManageReply::Gate { fortress: 6, structure: 140, state: 2 };
        assert_eq!(wire(&gate), [0x15, 1, 6, 0, 0, 0, 140, 0, 0, 0, 2, 0]);
    }

    /// 00888955.
    #[test]
    fn a_site_is_all_or_nothing() {
        assert_eq!(building_site(&[6, 0, 0, 0, 172, 0, 0, 0]), Some((6, 172)));
        assert_eq!((building_site(&[]), building_site(&[6, 0, 0, 0, 172])), (None, None));
        let mut post = vec![6, 0, 0, 0, 0x4e, 0x44];
        post.extend([1.5f32, 2., 3.].map(f32::to_le_bytes).concat());
        assert_eq!(guard_post(&post), Some((6, 17486, [1.5, 2., 3.])));
        assert_eq!((guard_post(&post[1..]), guard_post(&[])), (None, None));
        post[6..10].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(guard_post(&post), None);
        assert_eq!((repaired(&[77, 0, 0, 0]), repaired(&[]), repaired(&[77, 0, 0, 0, 0])), (Some(77), None, None));
    }

    /// 00DE6FF0. The addresses are those of the reads of each kind.
    #[test]
    fn war_news() {
        for (news, kind) in [
            (FortressNews::WarSoon, 1),
            (FortressNews::WarBegins, 2),
            (FortressNews::WarEndsIn30, 3),
            (FortressNews::WarEndsIn20, 4),
            (FortressNews::WarEndsIn10, 5),
            (FortressNews::WarEnds, 6),
            (FortressNews::WarEndsIn1, 9),
            (FortressNews::CaveCreated, 0x15),
            (FortressNews::CaveClosed, 0x16),
            (FortressNews::ApplicationBegins, 0x33),
            (FortressNews::ApplicationEnds, 0x34),
        ] {
            assert_eq!(wire(&news), [kind]);
        }
        // 00DE852E to 00DE8623
        let owner = FortressNews::NewOwner {
            fortress: 6,
            guild: "Ab".into(),
            master: "C".into(),
            introduction: "h".into(),
            guild_id: 7,
            crest: 0,
            alliance: 8,
            alliance_crest: 0,
        };
        #[rustfmt::skip]
        assert_eq!(wire(&owner), [
            8, 6, 0, 0, 0, 2, 0, b'A', b'b', 1, 0, b'C', 1, 0, b'h', 0,
            7, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0,
        ]);
        assert_eq!(wire(&FortressNews::SealBroken { fortress: 6 }), [0x0a, 6, 0, 0, 0]);
        // 00DE8C62 to 00DE8CE3
        let state = FortressNews::Structure { fortress: 6, unique_id: 77, structure: 140, state: 1, guild: None };
        assert_eq!(wire(&state), [0x0b, 6, 0, 0, 0, 77, 0, 0, 0, 140, 0, 0, 0, 1, 0]);
        // 00DE8E69
        let camp = FortressNews::Structure { fortress: 6, unique_id: 77, structure: 172, state: 1, guild: Some("Ab".into()) };
        assert_eq!(wire(&camp), [0x0b, 6, 0, 0, 0, 77, 0, 0, 0, 172, 0, 0, 0, 1, 0, 2, 0, b'A', b'b']);
        assert_eq!(wire(&FortressNews::Applied { fortress: 6, side: WarSide::Siege }), [0x0c, 6, 0, 0, 0, 0]);
        let cancelled = FortressNews::ApplicationCancelled { fortress: 6, side: WarSide::Defence };
        assert_eq!(wire(&cancelled), [0x0d, 6, 0, 0, 0, 1]);
        // 00DE99E7 and 00DE9F77
        assert_eq!(wire(&FortressNews::Rank { who: RankHolder::Own, rank: 1 }), [0x0e, 1, 1]);
        let other = FortressNews::Rank { who: RankHolder::Other { name: "Ab".into() }, rank: 6 };
        assert_eq!(wire(&other), [0x0e, 0, 2, 0, b'A', b'b', 6]);
        let kills = FortressNews::Kills { unknown: 0, kills: 45, deaths: 2 };
        assert_eq!(wire(&kills), [0x11, 0, 0, 0, 0, 45, 0, 0, 0, 2, 0, 0, 0]);
        // 00DEA067 to 00DEA328
        let row = StructureRow { structure: 137, ref_id: 22554, health: 464_000, state: 0, guild: None };
        let mut expected = vec![0x0f, 6, 0, 0, 0, 1, 137, 0, 0, 0];
        expected.extend(22554u32.to_le_bytes());
        expected.extend(464_000u32.to_le_bytes());
        expected.extend([0, 0, 0]);
        assert_eq!(wire(&FortressNews::Structures { fortress: 6, structures: vec![row] }), expected);
        assert_eq!(wire(&FortressNews::Employed { fortress: 6, mask: 1 }), [0x12, 6, 0, 0, 0, 1]);
        // 00DEA62F to 00DEA69F
        let guilds = FortressNews::Defenders { fortress: 6, guilds: vec![7, 9] };
        assert_eq!(wire(&guilds), [0x10, 6, 0, 0, 0, 2, 7, 0, 0, 0, 9, 0, 0, 0]);
    }

    /// 00DE6FF0.
    #[test]
    fn news() {
        let owned = FortressRow {
            fortress: 1,
            guild: "Ab".into(),
            guild_id: 7,
            master: "C".into(),
            introduction: "h".into(),
            alliance: 8,
            entry: Some(9),
            ..Default::default()
        };
        let free = FortressRow { fortress: 3, ..Default::default() };
        let list = FortressNews::List { fortresses: vec![owned, free], state: TAX_PERIOD, applied: 0 };
        #[rustfmt::skip]
        assert_eq!(wire(&list), [
            0, 2,
            1, 0, 0, 0, 2, 0, b'A', b'b', 7, 0, 0, 0, 1, 0, b'C', 1, 0, b'h', 0,
            0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 1, 9, 0, 0, 0, 0,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0,
        ]);
        assert_eq!(wire(&FortressNews::TaxRate { fortress: 1, rate: 10 }), [7, 1, 0, 0, 0, 10, 0]);
        assert_eq!(
            wire(&FortressNews::Introduction { fortress: 1, text: "h".into() }),
            [0x1a, 1, 0, 0, 0, 1, 0, b'h', 0]
        );
    }
}
