//! Guild wars and guild roles in iSRO 1.696.
//! Every layout names the client function that writes or reads it.
use crate::local_guild::GuildAck;
use skrillax_packet::Packet;
use skrillax_serde::*;

/// The period on the wire and the remaining time of a war without an end.
/// 00C3B4D0 and 00EAF5C8 compare with it.
pub const UNLIMITED: u32 = 0x7fff_ffff;
/// Client table 0146BE40, selected by the `victory` byte. 0 means that points
/// do not end the war. The client asserts that the byte is below 8.
pub const VICTORY_POINTS: [u32; 8] = [0, 5_000, 10_000, 50_000, 100_000, 150_000, 250_000, 300_000];

/// The packed length of a war, encoder 00C3B5D0: days in bits 10 to 14, hours
/// in bits 15 to 19 and minutes in bits 20 to 25.
pub fn period_seconds(period: u32) -> Option<u32> {
    let (days, hours, minutes) = (period >> 10 & 31, period >> 15 & 31, period >> 20 & 63);
    let known = period & !0x03ff_fc00 == 0 && days <= 30 && hours <= 23 && minutes <= 50 && minutes % 10 == 0;
    known.then_some(((days * 24 + hours) * 60 + minutes) * 60)
}

/// The terms of a war as 7110 and the question to the other master carry them.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct WarTerms {
    /// The client always writes 0 here.
    pub kind: u8,
    pub period: u32,
    pub victory: u8,
    pub gold: u32,
}

/// Writer 00D3DCD0, fields 00D3B4F0.
#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x7110)]
pub struct WarRequest {
    pub guild: String,
    pub terms: WarTerms,
}
crate::typed_text::read_typed!(WarRequest { guild: TypedText, terms: WarTerms });

/// Writer 00D3DB30. The client asks "Do you propose to end the war?" first.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7112)]
pub struct WarEndRequest {
    pub war: u32,
}

/// Writer 00D40580.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7113)]
pub struct WarRewardRequest {
    pub npc: u32,
}

/// Writer 00D40630.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7114)]
pub struct WarRewardQuestion {
    pub npc: u32,
}

/// Reader 00DBC9F0. It shows "no refundable rewards" for this code only.
pub const NO_WAR_REWARD: u16 = 0x4c45;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb114)]
pub enum WarRewardAnswer {
    #[silkroad(value = 1)]
    Success { gold: u32 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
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
    /// Reader 00DB8EE0.
    WarReply = 0xb110,
    /// Reader 00DB8F60.
    WarEndReply = 0xb112,
    /// Reader 00DBC990.
    WarRewardReply = 0xb113,
}

/// Reader 006F8280. An ID of 0 is a fatal error in 38F5. One of the guilds must
/// be that of the receiver (007086B0). `points` has the order of `guilds`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct WarDefinition {
    pub id: u32,
    pub remaining_secs: u32,
    pub victory: u8,
    pub gold: u32,
    pub guilds: [u32; 2],
    pub points: [u32; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct WarEntry {
    pub war: WarDefinition,
    /// The name of the other guild.
    pub enemy: String,
}

/// Reader 007129F0, called by 00DC81B0. It asserts that no war is known yet. A
/// new roster clears the old ones (0070E790), so this follows every roster.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3109)]
pub struct WarList {
    #[silkroad(size = 1)]
    pub wars: Vec<WarEntry>,
}

/// 38F5 kind 32h, reader 00DBB34C. The answer of the other guild.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum WarRefusal {
    #[silkroad(value = 0)]
    Refused { guild: String },
    #[silkroad(value = 2)]
    NoAnswer { guild: String },
}

/// Whose member scored in 38F5 kind 1Dh. 00EACBF0 asserts on any other value.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum WarScorer {
    #[silkroad(value = 1)]
    Own,
    #[silkroad(value = 2)]
    Enemy,
}

/// Writer 00D3C070.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70ff)]
pub struct RoleRequest {
    pub member: u32,
    pub role: u8,
}

/// Reader 00DE37F0. It reads the first number and does not use it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb0ff)]
pub enum RoleReply {
    #[silkroad(value = 1)]
    Success { guild: u32, member: u32, role: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Reader 00DE3FD0. It finds the member by name and does not use the number.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3103)]
pub struct RoleChange {
    pub guild: u32,
    pub name: String,
    pub role: u8,
}

/// The roles that 00DE37F0 has a name for.
pub mod role {
    pub const NONE: u8 = 0;
    pub const COMMANDER: u8 = 1;
    pub const DEPUTY: u8 = 2;
    pub const BATTLE: u8 = 4;
    pub const PRODUCTION: u8 = 8;
    pub const TRAINING: u8 = 0x10;
    pub const ENGINEER: u8 = 0x20;
}

pub trait GuildWarRegistryExt {
    fn register_guild_war_packets(self) -> Self;
}

impl GuildWarRegistryExt for skrillax_stream::registry::PacketRegistryBuilder {
    fn register_guild_war_packets(self) -> Self {
        self.register_incoming::<WarRequest>()
            .register_incoming::<WarEndRequest>()
            .register_incoming::<WarRewardRequest>()
            .register_incoming::<WarRewardQuestion>()
            .register_incoming::<RoleRequest>()
            .register_outgoing::<WarReply>()
            .register_outgoing::<WarEndReply>()
            .register_outgoing::<WarRewardReply>()
            .register_outgoing::<WarRewardAnswer>()
            .register_outgoing::<WarList>()
            .register_outgoing::<RoleReply>()
            .register_outgoing::<RoleChange>()
    }
}
