use silkroad_definitions::rarity::EntityRarity;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

/// Rust client only. A request never selects a character or asserts a role.
#[derive(Serialize, Deserialize, ByteSize, Packet, Debug, Clone, Copy)]
#[packet(opcode = 0x7f74)]
pub struct RoleQuery {
    pub version: u8,
}

#[derive(Serialize, Deserialize, ByteSize, Packet, Debug, Clone, Copy)]
#[packet(opcode = 0xbf74)]
pub struct RoleReply {
    pub version: u8,
    pub uid: u32,
    pub role: u8,
}

impl RoleReply {
    pub const VERSION: u8 = 1;
    pub const PLAYER: u8 = 0;
    pub const GM: u8 = 1;
    pub const EM: u8 = 2;
    pub const GA: u8 = 3;
    pub const DEVELOPER: u8 = 4;
}

/// A point in a region and the number of the world, which is 1 for the open one.
#[derive(Serialize, Deserialize, ByteSize, Debug, Clone, Copy, PartialEq)]
pub struct GmPlace {
    pub region: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub world: u16,
}

#[derive(Packet, Debug, Clone)]
#[packet(opcode = 0x7010)]
pub enum GmCommand {
    FindUser { name: String },
    GoTown,
    SetTime { hour: u8 },
    BlockLogout { name: String, seconds: u8 },
    AllowLogout { name: String },
    InitQuest { code: String },
    /// The official 1.711 console sends command 28 with no payload.
    ResetActiveHunts,
    ResetQuest { code: String },
    CompleteQuest { code: String },
    RemoveQuest { code: String },
    Zoe { ref_id: u32, amount: u8, rarity: EntityRarity },
    WorldStatus,
    MoveToUser { name: String },
    SpawnUniqueAll,
    AllReturn,
    ResetCooldown,
    Ping,
    /// The console calls it Ban.
    Kick { name: String },
    ToTown { name: String },
    Stat { name: String },
    /// PosTo and WP of the console.
    MoveTo { place: GmPlace },
    /// RecallUser. With a waypoint as third word the client adds its place (00A9BFF5).
    Summon { name: String, place: Option<GmPlace> },
    SummonGuild { name: String },
    MoveToNpc { name: String },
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
            Self::SetTime { .. } => 10,
            Self::Zoe { .. } => 12,
            Self::BlockLogout { .. } => 23,
            Self::AllowLogout { .. } => 24,
            Self::InitQuest { .. } => 27,
            Self::ResetActiveHunts | Self::ResetQuest { .. } => 28,
            Self::CompleteQuest { .. } => 29,
            Self::RemoveQuest { .. } => 30,
            Self::WorldStatus => 4,
            Self::MoveToUser { .. } => 8,
            Self::SpawnUniqueAll => 43,
            Self::AllReturn => 67,
            Self::ResetCooldown => 71,
            Self::Ping => 0x48,
            Self::Kick { .. } => 0x0D,
            Self::ToTown { .. } => 3,
            Self::Stat { .. } => 5,
            Self::MoveTo { .. } => 0x10,
            Self::Summon { .. } => 0x11,
            Self::SummonGuild { .. } => 0x12,
            Self::MoveToNpc { .. } => 0x1F,
            Self::Invisible => 0x0E,
            Self::Invincible => 0x0F,
            Self::Unsupported { id, .. } => *id,
        }
    }
}

impl ByteSize for GmCommand {
    fn byte_size(&self) -> usize {
        2 + match self {
            Self::SpawnMonster { .. } | Self::Zoe { .. } => 6,
            Self::SetTime { .. } => 1,
            Self::BlockLogout { name, .. } => 3 + name.len(),
            Self::AllowLogout { name } => 2 + name.len(),
            Self::InitQuest { code } | Self::ResetQuest { code } | Self::CompleteQuest { code }
            | Self::RemoveQuest { code } => 2 + code.len(),
            Self::MakeItem { .. } | Self::KillMonster { .. } => 5,
            Self::GoTown | Self::WorldStatus | Self::SpawnUniqueAll | Self::AllReturn | Self::ResetCooldown | Self::Ping => 0,
            Self::MoveToUser { name } | Self::FindUser { name } | Self::Kick { name } | Self::ToTown { name } | Self::Stat { name }
            | Self::SummonGuild { name } | Self::MoveToNpc { name } => 2 + name.len(),
            Self::MoveTo { place } => place.byte_size(),
            Self::Summon { name, place } => 2 + name.len() + place.map_or(0, |place| place.byte_size()),
            Self::Invisible | Self::Invincible | Self::ResetActiveHunts => 0,
            Self::Unsupported { payload, .. } => payload.len(),
        }
    }
}

impl Serialize for GmCommand {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.command_id().write_to(writer, ctx)?;
        match self {
            Self::SetTime { hour } => hour.write_to(writer, ctx)?,
            Self::BlockLogout { name, .. } | Self::AllowLogout { name } => {
                (name.len() as u16).write_to(writer, ctx)?;
                writer.extend_from_slice(name.as_bytes());
                if let Self::BlockLogout { seconds, .. } = self {
                    seconds.write_to(writer, ctx)?;
                }
            },
            Self::InitQuest { code } | Self::ResetQuest { code } | Self::CompleteQuest { code }
            | Self::RemoveQuest { code } => {
                (code.len() as u16).write_to(writer, ctx)?;
                writer.extend_from_slice(code.as_bytes());
            },
            Self::SpawnMonster { ref_id, amount, rarity } | Self::Zoe { ref_id, amount, rarity } => {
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
            Self::GoTown | Self::WorldStatus | Self::SpawnUniqueAll | Self::AllReturn | Self::ResetCooldown | Self::Ping => {},
            Self::MoveToUser { name } | Self::FindUser { name } | Self::Kick { name } | Self::ToTown { name } | Self::Stat { name }
            | Self::SummonGuild { name } | Self::MoveToNpc { name } => {
                (name.len() as u16).write_to(writer, ctx)?;
                writer.extend_from_slice(name.as_bytes());
            },
            Self::MoveTo { place } => place.write_to(writer, ctx)?,
            Self::Summon { name, place } => {
                (name.len() as u16).write_to(writer, ctx)?;
                writer.extend_from_slice(name.as_bytes());
                if let Some(place) = place {
                    place.write_to(writer, ctx)?;
                }
            },
            Self::Invisible | Self::Invincible | Self::ResetActiveHunts => {},
            Self::Unsupported { payload, .. } => writer.extend_from_slice(payload),
        }
        Ok(())
    }
}

fn read_name<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
    reader: &mut T,
    ctx: &SerdeContext,
    longest: usize,
) -> Result<String, SerializationError> {
    let len = usize::from(u16::read_from(reader, ctx)?);
    if !(1..=longest).contains(&len) {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidData).into());
    }
    let mut name = vec![0; len];
    reader.read_exact(&mut name)?;
    Ok(String::from_utf8_lossy(&name).into_owned())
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
            23 => Self::BlockLogout { name: read_name(reader, ctx, 12)?, seconds: u8::read_from(reader, ctx)? },
            24 => Self::AllowLogout { name: read_name(reader, ctx, 12)? },
            27 => Self::InitQuest { code: read_name(reader, ctx, 128)? },
            28 => {
                // Only an empty body means all hunts. Never expand a malformed
                // or truncated single-quest request into a journal-wide reset.
                let mut body = Vec::new();
                reader.read_to_end(&mut body)?;
                if body.is_empty() {
                    Self::ResetActiveHunts
                } else {
                    let mut rest = body.as_slice();
                    let code = read_name(&mut rest, ctx, 128)?;
                    if !rest.is_empty() {
                        return Err(std::io::Error::from(std::io::ErrorKind::InvalidData).into());
                    }
                    Self::ResetQuest { code }
                }
            },
            29 => Self::CompleteQuest { code: read_name(reader, ctx, 128)? },
            30 => Self::RemoveQuest { code: read_name(reader, ctx, 128)? },
            10 => Self::SetTime { hour: u8::read_from(reader, ctx)? },
            12 => Self::Zoe {
                ref_id: u32::read_from(reader, ctx)?,
                amount: u8::read_from(reader, ctx)?,
                rarity: EntityRarity::read_from(reader, ctx)?,
            },
            0x02 => Self::GoTown,
            0x04 => Self::WorldStatus,
            43 => Self::SpawnUniqueAll,
            67 => Self::AllReturn,
            71 => Self::ResetCooldown,
            0x48 => Self::Ping,
            0x14 => Self::KillMonster {
                unique_id: u32::read_from(reader, ctx)?,
                unknown: u8::read_from(reader, ctx)?,
            },
            id @ (1 | 3 | 5 | 8 | 0x0D | 0x11) => {
                let name = read_name(reader, ctx, 12)?;
                match id {
                    1 => Self::FindUser { name },
                    3 => Self::ToTown { name },
                    5 => Self::Stat { name },
                    8 => Self::MoveToUser { name },
                    0x0D => Self::Kick { name },
                    _ => {
                        let mut rest = Vec::new();
                        reader.read_to_end(&mut rest)?;
                        let place = match rest.as_slice() {
                            [] => None,
                            mut rest => Some(GmPlace::read_from(&mut rest, ctx)?),
                        };
                        Self::Summon { name, place }
                    },
                }
            },
            0x10 => Self::MoveTo { place: GmPlace::read_from(reader, ctx)? },
            0x12 => Self::SummonGuild { name: read_name(reader, ctx, 16)? },
            0x1F => Self::MoveToNpc { name: read_name(reader, ctx, 64)? },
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
            .register_incoming::<RoleQuery>().register_outgoing::<RoleReply>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn staff_requests_round_trip_1696() {
        let ctx=SerdeContext::default();
        for wire in [&[2u8,0][..], &[43,0], &[67,0], &[71,0], &[23,0,3,0,65,66,67,30], &[24,0,3,0,65,66,67],
            &[27,0,1,0,65], &[28,0,1,0,66], &[29,0,1,0,67], &[30,0,1,0,68], &[10,0,23], &[12,0,1,2,3,4,5,0], &[4,0], &[0x48,0], &[1,0,3,0,65,66,67], &[8,0,3,0,65,66,67], &[20,0,1,0,0,0,100],
            &[3,0,3,0,65,66,67], &[5,0,3,0,65,66,67], &[13,0,3,0,65,66,67], &[17,0,3,0,65,66,67], &[18,0,3,0,65,66,67],
            &[31,0,3,0,65,66,67], &[16,0, 0xa8,0x61, 0,0,128,63, 0,0,0,64, 0,0,64,64, 1,0],
            &[17,0,3,0,65,66,67, 0xa8,0x61, 0,0,128,63, 0,0,0,64, 0,0,64,64, 1,0]] {
            let cmd=GmCommand::read_from(&mut Cursor::new(wire),&ctx).unwrap();
            assert!(!matches!(cmd,GmCommand::Unsupported{..}));
            let mut buf=bytes::BytesMut::new();
            cmd.write_to(&mut buf,&ctx).unwrap();
            assert_eq!(buf.as_ref(),wire);
        }
    }

    #[test]
    fn resetq_accepts_only_a_bare_command_or_one_complete_code() {
        let ctx = SerdeContext::default();
        let decode = |wire: &[u8]| GmCommand::read_from(&mut Cursor::new(wire), &ctx);
        let reset = decode(&[28, 0]).unwrap();
        assert!(matches!(reset, GmCommand::ResetActiveHunts));
        assert_eq!(reset.byte_size(), 2);
        let mut out = bytes::BytesMut::new();
        reset.write_to(&mut out, &ctx).unwrap();
        assert_eq!(out.as_ref(), &[28, 0]);
        assert!(matches!(decode(&[28, 0, 1, 0, b'Q']), Ok(GmCommand::ResetQuest { code }) if code == "Q"));
        for wire in [&[27, 0][..], &[29, 0], &[30, 0], &[28, 0, 1], &[28, 0, 0, 0],
            &[28, 0, 2, 0, b'Q'], &[28, 0, 1, 0, b'Q', 0], &[28, 0, 129, 0]] {
            assert!(decode(wire).is_err(), "{wire:?}");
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
