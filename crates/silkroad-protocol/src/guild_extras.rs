//! Guild notice, points, level, titles, storage and alliances in iSRO 1.696.
//! Every layout names the client function that writes or reads it.
use crate::inventory::StorageDataChunk;
use crate::local_guild::GuildAck;
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Member rights beyond `CAN_INVITE` and `CAN_REMOVE`. The order is that of the
/// check boxes in `ifguildgrantpowerslot.txt`. 00EB7920 tests 1, 2, 4 and 16.
pub const CAN_TITLE: i32 = 4;
/// The same box. 00EA8DD0 sets bit 4 for its third box and counts the members
/// with that bit (00EA8950) as "union chatting people" (00EA97D0).
pub const CAN_UNION_CHAT: i32 = CAN_TITLE;
/// 00EA97D0 shows this as the most members with [`CAN_UNION_CHAT`], the master included.
pub const UNION_CHAT_LIMIT: usize = 12;
pub const CAN_STORE: i32 = 8;
pub const CAN_NOTICE: i32 = 16;

pub const MAX_GUILD_LEVEL: u8 = 5;
/// Client table 0146A8B8: guild points needed to leave each level.
const LEVEL_POINTS: [u32; 4] = [5_400, 50_400, 135_000, 378_000];
/// Client table 0146A8C8: gold needed to leave each level.
const LEVEL_GOLD: [u64; 4] = [3_000_000, 9_000_000, 15_000_000, 21_000_000];
/// Client table 0146BE28: members per level.
const LEVEL_MEMBERS: [u8; 5] = [15, 20, 25, 35, 50];

/// Guild points and gold for the step from this level to the next one.
pub fn level_cost(level: u8) -> Option<(u32, u64)> {
    let index = usize::from(level.checked_sub(1)?);
    Some((*LEVEL_POINTS.get(index)?, *LEVEL_GOLD.get(index)?))
}

pub fn member_limit(level: u8) -> u8 {
    LEVEL_MEMBERS[usize::from(level.clamp(1, MAX_GUILD_LEVEL)) - 1]
}

/// Writer 00D3FFE0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70f9)]
pub struct NoticeRequest {
    #[silkroad(size = 2)]
    pub title: String,
    #[silkroad(size = 2)]
    pub text: String,
}

/// Writer 00D2CCD5. One ability bit or zero for reset.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7259)]
pub struct MercenaryAbilityRequest {
    pub npc: u32,
    pub ability: u8,
}

/// Reader 00DE30A0. A success immediately changes the client's guild state.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb259)]
pub enum MercenaryAbilityReply {
    #[silkroad(value = 1)]
    Success { ability: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D403F0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7258)]
pub struct ContributeRequest {
    pub amount: u32,
}

/// Reader 00DE4E40.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb258)]
pub enum ContributeReply {
    #[silkroad(value = 1)]
    Success { amount: u32 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D3FF20.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70fa)]
pub struct LevelUpRequest {
    pub npc: u32,
}

/// Writer 00D40210. The title goes to one member, by character ID.
#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x7256)]
pub struct TitleRequest {
    pub member: u32,
    pub title: String,
}
crate::typed_text::read_typed!(TitleRequest { member: u32, title: TypedText });

/// Reader 00DE4590. It skips the guild ID.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb256)]
pub enum TitleReply {
    #[silkroad(value = 1)]
    Success { guild: u32, member: u32, title: String },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Reader 00DE4960. It finds the member by name and skips the ID.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3256)]
pub struct TitleChange {
    pub guild: u32,
    pub name: String,
    pub title: String,
}

/// Writer 00D4A000.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7250)]
pub struct StorageOpen {
    pub npc: u32,
}

/// Writer 00D4A000.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7251)]
pub struct StorageClose {
    pub npc: u32,
}

/// Writer 00D3C140.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7252)]
pub struct StorageContent {
    pub npc: u32,
}

pub const STORAGE_IN_USE: u16 = 0x4c48;

/// Reader 00DE5910. After `STORAGE_IN_USE` it always reads the member's name.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb250)]
pub struct StorageOpened {
    result: u8,
    #[silkroad(when = "result == 2")]
    error: Option<u16>,
    #[silkroad(when = "error == Some(0x4c48)")]
    user: Option<String>,
}

impl StorageOpened {
    pub fn success() -> Self {
        Self { result: 1, error: None, user: None }
    }

    pub fn failure(error: u16) -> Self {
        Self {
            result: 2,
            error: Some(error),
            user: (error == STORAGE_IN_USE).then(String::new),
        }
    }

    pub fn in_use(name: String) -> Self {
        Self { result: 2, error: Some(STORAGE_IN_USE), user: Some(name) }
    }
}

/// Reader 00DE31F0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3253)]
pub struct StorageBegin {
    pub gold: u64,
}

/// Reader 00DE32A0 collects the bytes. 00DE2540 parses them after `StorageEnd`
/// with the layout of personal storage.
#[derive(Clone, Debug, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3255)]
pub struct StorageChunk {
    pub data: Vec<u8>,
}

impl From<StorageDataChunk> for StorageChunk {
    fn from(chunk: StorageDataChunk) -> Self {
        Self { data: chunk.data }
    }
}

impl ByteSize for StorageChunk {
    fn byte_size(&self) -> usize {
        self.data.len()
    }
}

impl Serialize for StorageChunk {
    fn write_to(&self, writer: &mut bytes::BytesMut, _ctx: &SerdeContext) -> Result<(), SerializationError> {
        writer.extend_from_slice(&self.data);
        Ok(())
    }
}

/// Reader 00DE32D0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3254)]
pub struct StorageEnd;

/// Writer 00D3D870. The unique ID of the selected guild master.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70fb)]
pub struct AllianceInvite {
    pub target: u32,
}

/// Writer 00D3FE80.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70fc)]
pub struct AllianceLeave;

/// Writer 00D3FCF0.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70fd)]
pub struct AllianceExpel {
    pub guild: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct AllianceGuild {
    pub id: u32,
    pub name: String,
    pub level: u8,
    pub master: String,
    pub model: u32,
    pub members: u8,
}

/// Reader 007116F0. It asserts that no alliance is known yet. A new roster
/// clears the old one, so this follows every roster of an allied guild.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3102)]
pub struct AllianceInfo {
    pub id: u32,
    pub emblem: u32,
    pub leader: u32,
    #[silkroad(size = 1)]
    pub guilds: Vec<AllianceGuild>,
}

/// 38F5 kind 12h. Breakup has no guild field (00DBB0E4).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum AllianceDeparture {
    #[silkroad(value = 1)]
    Left { guild: u32 },
    #[silkroad(value = 2)]
    Expelled { guild: u32 },
    #[silkroad(value = 3)]
    Breakup,
}

#[test]
fn alliance_departure_layouts() {
    use crate::local_guild::GuildChange;
    let encode = |change| {
        let mut bytes = bytes::BytesMut::new();
        GuildChange::Alliance { change }.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        bytes.to_vec()
    };
    assert_eq!(encode(AllianceDeparture::Left { guild: 0x1234 }), [0x12, 1, 0x34, 0x12, 0, 0]);
    assert_eq!(encode(AllianceDeparture::Expelled { guild: 9 }), [0x12, 2, 9, 0, 0, 0]);
    assert_eq!(encode(AllianceDeparture::Breakup), [0x12, 3]);
}

/// 38F5 kind 5, reader 00EB5B70. Bits 2 (name) and 40h (flag) are not used here.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct GuildInfo {
    mask: u8,
    #[silkroad(when = "mask & 4 != 0")]
    level: Option<u8>,
    #[silkroad(when = "mask & 8 != 0")]
    points: Option<u32>,
    #[silkroad(when = "mask & 16 != 0")]
    notice: Option<Notice>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct Notice {
    #[silkroad(size = 2)]
    pub title: String,
    #[silkroad(size = 2)]
    pub text: String,
}

impl GuildInfo {
    pub fn points(points: u32) -> Self {
        Self { mask: 8, level: None, points: Some(points), notice: None }
    }

    pub fn level(level: u8, points: u32) -> Self {
        Self { mask: 4 | 8, level: Some(level), points: Some(points), notice: None }
    }

    pub fn notice(notice: Notice) -> Self {
        Self { mask: 16, level: None, points: None, notice: Some(notice) }
    }
}

/// 38F5 kind 6, reader 00EB6400. Only the fields that change here.
#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct MemberInfo {
    id: u32,
    mask: u8,
    #[silkroad(when = "mask & 1 != 0")]
    level: Option<u8>,
    #[silkroad(when = "mask & 1 != 0")]
    highest_level: Option<u8>,
    #[silkroad(when = "mask & 2 != 0")]
    offline: Option<bool>,
    #[silkroad(when = "mask & 8 != 0")]
    contribution: Option<u32>,
    #[silkroad(when = "mask & 128 != 0")]
    region: Option<u16>,
}

impl MemberInfo {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn offline(id: u32, offline: bool) -> Self {
        Self { id, mask: 2, offline: Some(offline), ..Default::default() }
    }

    pub fn contribution(id: u32, points: u32) -> Self {
        Self { id, mask: 8, contribution: Some(points), ..Default::default() }
    }

    /// The window marks the level as new when it is not below the highest one
    /// that the member ever had (00EB64BF).
    pub fn level(id: u32, level: u8, highest: u8) -> Self {
        Self { id, mask: 1, level: Some(level), highest_level: Some(highest), ..Default::default() }
    }

    pub fn region(id: u32, region: u16) -> Self {
        Self { id, mask: 128, region: Some(region), ..Default::default() }
    }
}

macro_rules! acknowledged {
    ($($(#[$doc:meta])* $name:ident = $opcode:literal),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
        #[packet(opcode = $opcode)]
        pub struct $name {
            pub result: GuildAck,
        }
    )*};
}

acknowledged! {
    /// Reader 00DBC2A0.
    NoticeReply = 0xb0f9,
    /// Reader 00DBC200.
    LevelUpReply = 0xb0fa,
    /// Reader 00DE6BD0.
    StorageClosed = 0xb251,
    /// Reader 00DE3190 accepts a refusal only. The answer to a valid request is
    /// `StorageBegin`, `StorageChunk` and `StorageEnd`.
    StorageContentReply = 0xb252,
    /// Reader 00DB9850.
    AllianceInviteReply = 0xb0fb,
    /// Reader 00DBC1A0.
    AllianceLeaveReply = 0xb0fc,
    /// Reader 00DB97F0.
    AllianceExpelReply = 0xb0fd,
}

pub trait GuildExtrasRegistryExt {
    fn register_guild_extras_packets(self) -> Self;
}

impl GuildExtrasRegistryExt for skrillax_stream::registry::PacketRegistryBuilder {
    fn register_guild_extras_packets(self) -> Self {
        self.register_incoming::<NoticeRequest>()
            .register_incoming::<ContributeRequest>()
            .register_incoming::<MercenaryAbilityRequest>()
            .register_outgoing::<MercenaryAbilityReply>()
            .register_incoming::<LevelUpRequest>()
            .register_incoming::<TitleRequest>()
            .register_incoming::<StorageOpen>()
            .register_incoming::<StorageClose>()
            .register_incoming::<StorageContent>()
            .register_incoming::<AllianceInvite>()
            .register_incoming::<AllianceLeave>()
            .register_incoming::<AllianceExpel>()
            .register_outgoing::<NoticeReply>()
            .register_outgoing::<ContributeReply>()
            .register_outgoing::<LevelUpReply>()
            .register_outgoing::<TitleReply>()
            .register_outgoing::<TitleChange>()
            .register_outgoing::<StorageOpened>()
            .register_outgoing::<StorageClosed>()
            .register_outgoing::<StorageContentReply>()
            .register_outgoing::<StorageBegin>()
            .register_outgoing::<StorageChunk>()
            .register_outgoing::<StorageEnd>()
            .register_outgoing::<AllianceInviteReply>()
            .register_outgoing::<AllianceLeaveReply>()
            .register_outgoing::<AllianceExpelReply>()
            .register_outgoing::<AllianceInfo>()
    }
}
