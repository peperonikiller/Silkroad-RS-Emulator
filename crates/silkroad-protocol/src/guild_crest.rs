//! Guild and alliance crests in iSRO 1.696. The picture has 16 by 16 pixels of
//! one byte each, a number in the client's own palette.
use skrillax_packet::Packet;
use skrillax_serde::*;

pub const CREST_BYTES: usize = 256;
pub const GUILD_CREST: u8 = 1;
pub const ALLIANCE_CREST: u8 = 2;

/// Writer 009C2970. The client asks when it has no file for a crest number.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x766c)]
pub struct CrestRequest {
    pub kind: u8,
    /// The guild, also for the crest of its alliance (009C2C1A, 009C2D9D).
    pub guild: u32,
}

/// Reader 00DC7F70. It reads nothing after any other first byte.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb66c)]
pub enum CrestReply {
    #[silkroad(value = 1)]
    Success {
        kind: u8,
        number: u32,
        pixels: [u8; CREST_BYTES],
        /// 009C2760 looks this name up and ignores one it does not know.
        guild: String,
    },
}

/// Reader 00DE3310. The number 0 removes the crest.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3257)]
pub enum CrestChange {
    #[silkroad(value = 1)]
    Guild { guild: u32, name: String, number: u32 },
    #[silkroad(value = 2)]
    Alliance {
        alliance: u32,
        #[silkroad(size = 1)]
        guilds: Vec<String>,
        number: u32,
    },
}

pub trait GuildCrestRegistryExt {
    fn register_guild_crest_packets(self) -> Self;
}

impl GuildCrestRegistryExt for skrillax_stream::registry::PacketRegistryBuilder {
    fn register_guild_crest_packets(self) -> Self {
        self.register_incoming::<CrestRequest>()
            .register_outgoing::<CrestReply>()
            .register_outgoing::<CrestChange>()
    }
}
