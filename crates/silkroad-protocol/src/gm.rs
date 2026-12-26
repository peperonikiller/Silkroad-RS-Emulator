use silkroad_definitions::rarity::EntityRarity;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

#[derive(Packet, Debug, Clone)]
#[packet(opcode = 0x7010)]
pub enum GmCommand {
    FindUser { name: String },
    GoTown,
    WorldStatus,
    MoveToUser { name: String },
    Ping,
    BanUser { name: String },
    SpawnMonster {
        ref_id: u32,
        amount: u8,
        rarity: EntityRarity,
    },
    Invisible,
    Invincible,
    MakeItem { ref_id: u32, upgrade: u8 },
    KillMonster { unique_id: u32, unknown: u8 },
    Unsupported { id: u16, payload: Vec<u8> },
}

impl GmCommand {
    pub fn command_id(&self) -> u16 {
        match self {
            Self::SpawnMonster { .. } => 0x06,
            Self::MakeItem { .. } => 0x07,
            Self::KillMonster { .. } => 0x14,
            Self::FindUser { .. } => 1,
            Self::GoTown => 2,
            Self::WorldStatus => 4,
            Self::MoveToUser { .. } => 8,
            Self::Ping => 0x48,
            Self::BanUser { .. } => 0x0D,
            Self::Invisible => 0x0E,
            Self::Invincible => 0x0F,
            Self::Unsupported { id, .. } => *id,
        }
    }
}

impl ByteSize for GmCommand {
    fn byte_size(&self) -> usize {
        2 + match self {
            Self::SpawnMonster { .. } => 6,
            Self::MakeItem { .. } | Self::KillMonster { .. } => 5,
            Self::GoTown | Self::WorldStatus | Self::Ping => 0,
            Self::MoveToUser { name } | Self::FindUser { name } | Self::BanUser { name } => 2 + name.len(),
            Self::Invisible | Self::Invincible => 0,
            Self::Unsupported { payload, .. } => payload.len(),
        }
    }
}

impl Serialize for GmCommand {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.command_id().write_to(writer, ctx)?;
        match self {
            Self::SpawnMonster { ref_id, amount, rarity } => {
                ref_id.write_to(writer, ctx)?;
                amount.write_to(writer, ctx)?;
                rarity.write_to(writer, ctx)?;
            },
            Self::MakeItem { ref_id, upgrade } => {
                ref_id.write_to(writer, ctx)?;
                upgrade.write_to(writer, ctx)?;
            },
            Self::KillMonster { unique_id, unknown } => {
                unique_id.write_to(writer, ctx)?;
                unknown.write_to(writer, ctx)?;
            },
            Self::GoTown | Self::WorldStatus | Self::Ping => {},
            Self::MoveToUser { name } | Self::FindUser { name } | Self::BanUser { name } => {
                (name.len() as u16).write_to(writer, ctx)?;
                writer.extend_from_slice(name.as_bytes());
            },
            Self::Invisible | Self::Invincible => {},
            Self::Unsupported { payload, .. } => writer.extend_from_slice(payload),
        }
        Ok(())
    }
}

impl Deserialize for GmCommand {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        Ok(match u16::read_from(reader, ctx)? {
            0x06 => Self::SpawnMonster {
                ref_id: u32::read_from(reader, ctx)?,
                amount: u8::read_from(reader, ctx)?,
                rarity: EntityRarity::read_from(reader, ctx)?,
            },
            0x07 => Self::MakeItem {
                ref_id: u32::read_from(reader, ctx)?,
                upgrade: u8::read_from(reader, ctx)?,
            },
            0x02 => Self::GoTown,
            0x04 => Self::WorldStatus,
            0x48 => Self::Ping,
            0x14 => Self::KillMonster {
                unique_id: u32::read_from(reader, ctx)?,
                unknown: u8::read_from(reader, ctx)?,
            },
            id @ (1 | 8) => {
                let len = usize::from(u16::read_from(reader, ctx)?);
                if !(1..=12).contains(&len) {
                    return Err(std::io::Error::from(std::io::ErrorKind::InvalidData).into());
                }
                let mut name = vec![0; len];
                reader.read_exact(&mut name)?;
                let name = String::from_utf8_lossy(&name).into_owned();
                if id == 1 { Self::FindUser { name } } else { Self::MoveToUser { name } }
            },
            0x0D => {
                let len = usize::from(u16::read_from(reader, ctx)?);
                let mut name = vec![0; len];
                reader.read_exact(&mut name)?;
                Self::BanUser { name: String::from_utf8(name)? }
            },
            0x0E => Self::Invisible,
            0x0F => Self::Invincible,
            id => {
                let mut payload = Vec::new();
                reader.read_to_end(&mut payload)?;
                Self::Unsupported { id, payload }
            },
        })
    }
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
#[silkroad(size = 2)]
pub enum GmSuccessResult {
    #[silkroad(value = 1)]
    Message(String),
    #[silkroad(value = 4)]
    EntityIds { player: u32, mob: u32, item: u32 },
    #[silkroad(value = 0x15)]
    EventScriptRegisterOk,
    #[silkroad(value = 0x16)]
    EventScriptUnRegisterOk,
    #[silkroad(value = 0x21)]
    SiegeManagerOk,
    #[silkroad(value = 0x31)]
    ClearInventoryOk,
    #[silkroad(value = 0x38)]
    CheckMacroUserOk,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
pub enum GmResponseResult {
    #[silkroad(value = 1)]
    Success(GmSuccessResult),
    #[silkroad(value = 0)]
    Failure,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Packet, Debug)]
#[packet(opcode = 0xB010)]
pub struct GmResponse {
    pub result: GmResponseResult,
}

impl GmResponse {
    pub fn failure() -> Self {
        Self { result: GmResponseResult::Failure }
    }

    pub fn success_message(message: String) -> Self {
        GmResponse {
            result: GmResponseResult::Success(GmSuccessResult::Message(message)),
        }
    }

    pub fn print_entity_ids(player_id: u32, mob_id: u32, item_id: u32) -> Self {
        GmResponse {
            result: GmResponseResult::Success(GmSuccessResult::EntityIds {
                player: player_id,
                mob: mob_id,
                item: item_id,
            }),
        }
    }
}

pub trait GmPacketRegistryExt {
    fn register_gm_packets(self) -> Self;
}

impl GmPacketRegistryExt for PacketRegistryBuilder {
    fn register_gm_packets(self) -> Self {
        self.register_incoming::<GmCommand>().register_outgoing::<GmResponse>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn staff_requests_round_trip_1696() {
        let ctx=SerdeContext::default();
        for wire in [&[2u8,0][..], &[4,0], &[0x48,0], &[1,0,3,0,65,66,67], &[8,0,3,0,65,66,67], &[20,0,1,0,0,0,100]] {
            let cmd=GmCommand::read_from(&mut Cursor::new(wire),&ctx).unwrap();
            assert!(!matches!(cmd,GmCommand::Unsupported{..}));
            let mut buf=bytes::BytesMut::new();
            cmd.write_to(&mut buf,&ctx).unwrap();
            assert_eq!(buf.as_ref(),wire);
        }
    }

    #[test]
    fn unimplemented_subcommand_retains_its_payload() {
        let ctx = SerdeContext::default();
        let wire = [0x38, 0, 0xab, 0xcd];
        let decoded = GmCommand::read_from(&mut Cursor::new(wire), &ctx).unwrap();
        assert!(matches!(&decoded, GmCommand::Unsupported { id: 0x38, payload } if payload == &[0xab, 0xcd]));
        let mut out = bytes::BytesMut::new();
        decoded.write_to(&mut out, &ctx).unwrap();
        assert_eq!(out.as_ref(), &wire);
    }
}
