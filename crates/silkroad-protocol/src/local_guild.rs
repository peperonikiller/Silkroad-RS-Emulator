use skrillax_packet::Packet;
use skrillax_serde::*;

// Local extension, only emitted after a client subscribes.
pub const REFRESH: u8 = 0;
pub const CREATE: u8 = 1;
pub const INVITE: u8 = 2;
pub const ACCEPT: u8 = 3;
pub const DECLINE: u8 = 4;
pub const PROMOTE: u8 = 5;
pub const DEMOTE: u8 = 6;
pub const REMOVE: u8 = 7;
pub const LEAVE: u8 = 8;
pub const TRANSFER: u8 = 9;
pub const DISBAND: u8 = 10;
pub const PERMISSIONS: u8 = 11;
pub const CAN_INVITE: u8 = 1;
pub const CAN_REMOVE: u8 = 2;
pub const ALL_RIGHTS: u8 = 31;
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7f71)]
pub struct GuildRequest {
    pub op: u8,
    pub guild: u32,
    pub argument: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Default, PartialEq, Eq)]
pub struct Member {
    pub id: u32,
    pub rights: u8,
    pub name: String,
    pub grade: u8,
    pub level: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, Default, PartialEq, Eq)]
#[packet(opcode = 0xbf71)]
pub struct GuildState {
    pub rights: u8,
    pub status: String,
    pub guild: u32,
    pub name: String,
    pub grade: u8,
    pub inviter: String,
    pub members: Vec<Member>,
}

pub const MANAGER: u32 = 2021;

/// Manager titles in the 1.696 textdata_object tables. Exclude fortress NPCs,
/// mission doubles and guild agents who are not guild managers.
pub fn is_guild_manager(code: &str) -> bool {
    matches!(code, "NPC_CH_GENARAL_SP" | "NPC_WC_GUILD" | "NPC_KT_GUILD" |
        "NPC_EU_GUILD" | "NPC_CA_GUILD" | "NPC_SD_M_AREA_GUILD" |
        "NPC_SD_T_AREA_GUILD2" | "NPC_AR_GUILD")
}
// 1.696 dispatches service 13 to action 18 for unaffiliated players.
pub const CREATE_MASK: u64 = 1 << 13;
pub const MIN_LEVEL: u8 = 20;
pub const FEE: u64 = 500_000;

#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x70f0)]
pub struct GuildCreate {
    pub npc: u32,
    pub name: String,
}
crate::typed_text::read_typed!(GuildCreate { npc: u32, name: TypedText });

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0f0)]
pub struct GuildCreated {
    pub result: Creation,
}

// 1.696 reads a single master record for a newly founded guild.
// Empty notices are two zero-length UTF-16 strings. No alliance entries.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum Creation {
    #[silkroad(value = 2)]
    Failure { error: u16 },
    #[silkroad(value = 1)]
    Success {
        guild: u32,
        name: String,
        level: u8,
        points: u32,
        title_len: u16,
        notice_len: u16,
        emblem: u32,
        flags: u8,
        count: u8,
        id: u32,
        master: String,
        rank: u8,
        character_level: u8,
        contribution: u32,
        permissions: u32,
        war_contribution: u32,
        war_kills: u32,
        war_deaths: u32,
        nickname: String,
        model: u32,
        siege: u8,
        region: u16,
        last_seen: u32,
        reserved: u32,
        status: u8,
        alliance_count: u8,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x34b3)]
pub struct GuildBegin;
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x34b4)]
pub struct GuildEnd;

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3101)]
pub struct GuildRoster {
    pub id: u32,
    pub name: String,
    pub level: u8,
    pub points: u32,
    // 712190 reads both with 6F8080 (UTF-16).
    #[silkroad(size = 2)]
    pub title: String,
    #[silkroad(size = 2)]
    pub notice: String,
    pub emblem: u32,
    pub flags: u8,
    #[silkroad(size = 1)]
    pub members: Vec<GuildRow>,
    #[silkroad(size = 1)]
    pub votes: Vec<crate::guild_events::OpenVote>,
}
/// Reader 00712190, stored by 00707D10. A founded guild (B0F0) has the same row.
#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize)]
pub struct GuildRow {
    pub id: u32,
    pub name: String,
    pub rank: u8,
    pub level: u8,
    pub contribution: u32,
    pub permissions: u32,
    /// The three values of the war page (00EAEC8A). A kill adds to them (00EACBF0).
    pub war_contribution: u32,
    pub war_kills: u32,
    pub war_deaths: u32,
    pub nickname: String,
    /// The character, for the picture of the race (00EB9967).
    pub model: u32,
    pub siege: u8,
    pub region: u16,
    /// The last logout, see [`packed_date`]. Shown while the member is offline.
    pub last_seen: u32,
    /// When the member reached the highest level, in the same format. The
    /// window marks the level for a week (00708078 to 0070813D). 0 is long ago.
    pub reserved: u32,
    pub status: u8,
}

/// The dates of a guild row (00707F54). Month and day start at 1, unlike in
/// `PackedSilkroadTime`. 0 when the client cannot show the year.
pub fn packed_date(time: chrono::DateTime<chrono::Utc>) -> u32 {
    use chrono::{Datelike, Timelike};
    if !(2000..=2063).contains(&time.year()) {
        return 0;
    }
    (time.year() - 2000) as u32
        | time.month() << 6
        | time.day() << 10
        | time.hour() << 15
        | time.minute() << 20
        | time.second() << 26
}

// 1.696 guild officer and Guild Manager requests.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum GuildAck {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error: u16 },
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x38f5)]
pub enum GuildChange {
    #[silkroad(value = 1)]
    Disband,
    #[silkroad(value = 3)]
    Removed { id: u32, reason: u8 },
    #[silkroad(value = 5)]
    Guild { info: crate::guild_extras::GuildInfo },
    #[silkroad(value = 6)]
    Member { info: crate::guild_extras::MemberInfo },
    /// 00DBAD25 resolves departing guilds against the previous 3102 roster.
    #[silkroad(value = 0x12)]
    Alliance { change: crate::guild_extras::AllianceDeparture },
    /// Reader 00DBB1AC. 00EAD380 asserts that nobody has points yet.
    #[silkroad(value = 0x19)]
    WarStarted { entry: crate::guild_war::WarEntry },
    /// Reader 00DBBACA, the same as for kind 1Bh. The war ends in 60 seconds.
    #[silkroad(value = 0x1a)]
    WarClosing { war: u32 },
    /// Reader 00DBB83F. The client says "lost" unless the winner is its guild.
    #[silkroad(value = 0x1c)]
    WarOver { war: u32, winner: u32 },
    /// Readers 00DBBCB6 and 00EACBF0. `points` is what this kill was worth.
    /// `member` is of the receiver's guild and in the roster, the other person
    /// is `name`. A second text follows only when that name is empty.
    #[silkroad(value = 0x1d)]
    WarKill { scorer: crate::guild_war::WarScorer, war: u32, points: u32, member: u32, name: String },
    /// Reader 00DBBF21. Must be above 0.
    #[silkroad(value = 0x1f)]
    WarRemaining { war: u32, secs: u32 },
    /// Reader 00DBBFAB. A guild at war with the receiver has a new name.
    #[silkroad(value = 0x23)]
    WarRenamed { guild: u32, name: String },
    #[silkroad(value = 0x32)]
    WarRefused { answer: crate::guild_war::WarRefusal },
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70f1)]
pub struct GuildBreak {
    pub npc: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0f1)]
pub struct GuildBreakReply {
    pub result: GuildAck,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70f2)]
pub struct GuildLeave {
    pub npc: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0f2)]
pub struct GuildLeaveReply {
    pub result: GuildAck,
}
#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x70f3)]
pub struct GuildInvite {
    pub name: String,
}
crate::typed_text::read_typed!(GuildInvite { name: TypedText });
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0f3)]
pub struct GuildInviteReply {
    pub result: GuildAck,
}
#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x70f4)]
pub struct GuildKick {
    pub name: String,
}
crate::typed_text::read_typed!(GuildKick { name: TypedText });
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb0f4)]
pub struct GuildKickReply {
    pub result: GuildAck,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7103)]
pub struct GuildTransfer {
    pub npc: u32,
    pub member: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb103)]
pub struct GuildTransferReply {
    pub result: GuildAck,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct Grant {
    pub member: u32,
    pub rights: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7104)]
pub struct GuildPermissions {
    #[silkroad(size = 1)]
    pub changes: Vec<Grant>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb104)]
pub struct GuildPermissionsReply {
    pub result: GuildAck,
}
