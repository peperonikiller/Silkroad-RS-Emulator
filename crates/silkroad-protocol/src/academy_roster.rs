//! Official 1.696 login snapshot. Independent of the local BF72 extension.
use skrillax_packet::Packet;
use skrillax_serde::*;

// The reader copies 16 bytes for each date. No founding or enrollment
// timestamps are recorded in the local schema. Preserve unknown dates as zero.
#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize)]
pub struct AcademyDate {
    low: u64,
    high: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize)]
pub struct AcademyMember {
    pub academy_id: u32,
    pub character_id: u32,
    pub model: u32,
    pub name: String,
    pub rank: u8,
    pub entry_level: u8,
    pub joined: AcademyDate,
    pub reserved: u8,
    pub level: u8,
    pub progress: u32,
    pub offline: bool,
    pub extra: u32,
    pub counters: u64,
    pub description: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3c81)]
pub struct AcademyRoster {
    pub academy_id: u32,
    pub founded: AcademyDate,
    pub reserved: u8,
    // Empty UTF-16 fields use zero code units.
    pub title_units: u16,
    pub notice_units: u16,
    pub members: Vec<AcademyMember>,
}

// 1.696 D3FB90 writes the evaluation only. Identity comes from the connection.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7475)]
pub struct GraduateRequest {
    pub evaluation: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb475)]
pub enum GraduateReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

// E00910 case 4 looks up the character in the previously delivered roster.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3c80)]
pub enum AcademyUpdate {
    #[silkroad(value = 4)]
    Graduated { character_id: u32, kind: u8 },
}
