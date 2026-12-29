use crate::typed_text::TypedText;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;
use std::fmt::{Debug, Formatter};
use crate::macro_settings::MacroSection;

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, Deserialize, ByteSize, Debug)]
#[silkroad(after_deserialize = "mark_character_list_action")]
pub enum CharacterListAction {
    #[silkroad(value = 1)]
    Create,
    #[silkroad(value = 2)]
    List,
    #[silkroad(value = 3)]
    Delete,
    #[silkroad(value = 4)]
    CheckName,
    #[silkroad(value = 5)]
    Restore,
    #[silkroad(value = 9)]
    ShowJobSpread,
    #[silkroad(value = 0x10)]
    AssignJob,
}

fn mark_character_list_action(action: &CharacterListAction, ctx: &SerdeContext) -> Result<(), SerializationError> {
    let kind = match action {
        CharacterListAction::List => CharacterListRequestType::CharacterList,
        CharacterListAction::ShowJobSpread => CharacterListRequestType::ShowSpread,
        _ => CharacterListRequestType::Empty,
    };
    ctx.set(kind);
    Ok(())
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Deserialize, Serialize, ByteSize, Debug)]
#[silkroad(size = 2)]
pub enum CharacterListError {
    /// The client shows no message for this one (00FF8230).
    #[silkroad(value = 0x401)]
    Nothing,
    #[silkroad(value = 0x403)]
    InvalidCharacterData,
    #[silkroad(value = 0x404)]
    WeaponRequired,
    #[silkroad(value = 0x405)]
    TooManyCharacters,
    #[silkroad(value = 0x406)]
    CouldntCreateCharacter,
    #[silkroad(value = 0x409)]
    UnknownGameserver,
    #[silkroad(value = 0x40C)]
    NameTooLong,
    #[silkroad(value = 0x40D)]
    InvalidName,
    #[silkroad(value = 0x410)]
    NameAlreadyUsed,
    #[silkroad(value = 0x411)]
    ConnectionOverlay,
    #[silkroad(value = 0x414)]
    ReachedCapacity,
    #[silkroad(value = 0x415)]
    FailedToJoinWorld,
    #[silkroad(value = 0x418)]
    CouldntConnectToServer,
    #[silkroad(value = 0x41F)]
    JobConfirmationFailed,
}

#[derive(Copy, Clone)]
enum CharacterListRequestType {
    CharacterList,
    ShowSpread,
    Empty,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
#[silkroad(size = 0)]
pub enum CharacterListContent {
    #[silkroad(
        when = "matches!(ctx.get::<CharacterListRequestType>(), Some(CharacterListRequestType::CharacterList))"
    )]
    Characters {
        characters: Vec<CharacterListEntry>,
        job: u8,
    },
    #[silkroad(when = "matches!(ctx.get::<CharacterListRequestType>(), Some(CharacterListRequestType::ShowSpread))")]
    JobSpread { hunters: u8, thieves: u8 },
    #[silkroad(when = "true")]
    Empty,
}

impl CharacterListContent {
    pub fn characters(characters: Vec<CharacterListEntry>, job: u8) -> Self {
        CharacterListContent::Characters { characters, job }
    }

    pub fn jobspread(hunters: u8, thieves: u8) -> Self {
        CharacterListContent::JobSpread { hunters, thieves }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
#[silkroad(after_deserialize = "after_list_result")]
pub enum CharacterListResult {
    #[silkroad(value = 1)]
    Ok { content: CharacterListContent },
    #[silkroad(value = 2)]
    Failure { error: CharacterListError },
}

fn after_list_result(_result: &CharacterListResult, ctx: &SerdeContext) -> Result<(), SerializationError> {
    ctx.unset::<CharacterListRequestType>();
    Ok(())
}

impl CharacterListResult {
    pub fn ok(content: CharacterListContent) -> Self {
        CharacterListResult::Ok { content }
    }

    pub fn error(error: CharacterListError) -> Self {
        CharacterListResult::Failure { error }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Debug)]
pub enum CharacterListRequestAction {
    #[silkroad(value = 1)]
    Create {
        character_name: TypedText,
        ref_id: u32,
        scale: u8,
        chest: u32,
        pants: u32,
        boots: u32,
        weapon: u32,
    },
    #[silkroad(value = 2)]
    List,
    #[silkroad(value = 3)]
    Delete { character_name: TypedText },
    #[silkroad(value = 4)]
    CheckName { character_name: TypedText },
    #[silkroad(value = 5)]
    Restore { character_name: TypedText },
    #[silkroad(value = 9)]
    ShowJobSpread,
    #[silkroad(value = 0x10)]
    AssignJob { character_name: TypedText, job: u8 },
}

impl CharacterListRequestAction {
    pub fn create(
        character_name: String,
        ref_id: u32,
        scale: u8,
        chest: u32,
        pants: u32,
        boots: u32,
        weapon: u32,
    ) -> Self {
        CharacterListRequestAction::Create {
            character_name: character_name.into(),
            ref_id,
            scale,
            chest,
            pants,
            boots,
            weapon,
        }
    }

    pub fn delete(character_name: String) -> Self {
        CharacterListRequestAction::Delete { character_name: character_name.into() }
    }

    pub fn checkname(character_name: String) -> Self {
        CharacterListRequestAction::CheckName { character_name: character_name.into() }
    }

    pub fn restore(character_name: String) -> Self {
        CharacterListRequestAction::Restore { character_name: character_name.into() }
    }

    pub fn assignjob(character_name: String, job: u8) -> Self {
        CharacterListRequestAction::AssignJob { character_name: character_name.into(), job }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Debug)]
pub enum CharacterJoinResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error: CharacterListError },
}

impl CharacterJoinResult {
    pub fn error(error: CharacterListError) -> Self {
        CharacterJoinResult::Failure { error }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize)]
pub enum TimeInformation {
    #[silkroad(value = 1)]
    Deleting {
        last_logout: PackedSilkroadTime,
        deletion_time_remaining: u32,
    },
    #[silkroad(value = 0)]
    Playable { last_logout: PackedSilkroadTime },
}

impl Debug for TimeInformation {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            TimeInformation::Deleting {
                last_logout,
                deletion_time_remaining,
            } => f
                .debug_struct("TimeInformation::Deleting")
                .field("last_logout", &last_logout.timestamp())
                .field("deletion_time_remaining", deletion_time_remaining)
                .finish(),
            TimeInformation::Playable { last_logout } => f
                .debug_struct("TimeInformation::Playable")
                .field("last_logout", &last_logout.timestamp())
                .finish(),
        }
    }
}

impl TimeInformation {
    pub fn deleting(last_logout: PackedSilkroadTime, deletion_time_remaining: u32) -> Self {
        TimeInformation::Deleting {
            last_logout,
            deletion_time_remaining,
        }
    }

    pub fn playable(last_logout: PackedSilkroadTime) -> Self {
        TimeInformation::Playable { last_logout }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Debug)]
pub struct CharacterListEquippedItem {
    pub id: u32,
    pub upgrade_level: u8,
}

impl CharacterListEquippedItem {
    pub fn new(id: u32, upgrade_level: u8) -> Self {
        CharacterListEquippedItem { id, upgrade_level }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, ByteSize)]
/// The roster reader 00FE26C0 takes a u32 and a u8 for each avatar entry
/// (00FE2AE2, 00FE2AFA), the same as for the equipment before it.
pub struct CharacterListAvatarItem {
    pub id: u32,
    pub upgrade_level: u8,
}

impl CharacterListAvatarItem {
    pub fn new(id: u32, upgrade_level: u8) -> Self {
        CharacterListAvatarItem { id, upgrade_level }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct CharacterListEntry {
    pub ref_id: u32,
    pub name: String,
    pub unknown: String,
    pub scale: u8,
    pub level: u8,
    pub exp: u64,
    pub strength: u16,
    pub intelligence: u16,
    pub stat_points: u16,
    pub sp: u32,
    pub hp: u32,
    pub mp: u32,
    pub region: u16,
    pub playtime_info: TimeInformation,
    pub guild_member_class: u8,
    pub guild_rename_required: Option<String>,
    pub academy_member_class: u8,
    pub equipped_items: Vec<CharacterListEquippedItem>,
    pub avatar_items: Vec<CharacterListAvatarItem>,
}

impl CharacterListEntry {
    pub fn new(
        ref_id: u32,
        name: String,
        scale: u8,
        level: u8,
        exp: u64,
        strength: u16,
        intelligence: u16,
        stat_points: u16,
        sp: u32,
        hp: u32,
        mp: u32,
        region: u16,
        playtime_info: TimeInformation,
        guild_member_class: u8,
        guild_rename_required: Option<String>,
        academy_member_class: u8,
        equipped_items: Vec<CharacterListEquippedItem>,
        avatar_items: Vec<CharacterListAvatarItem>,
    ) -> Self {
        CharacterListEntry {
            ref_id,
            name,
            unknown: String::new(),
            scale,
            level,
            exp,
            strength,
            intelligence,
            stat_points,
            sp,
            hp,
            mp,
            region,
            playtime_info,
            guild_member_class,
            guild_rename_required,
            academy_member_class,
            equipped_items,
            avatar_items,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB007)]
#[silkroad(before_serialize = "track_result", after_serialize = "unset_result")]
pub struct CharacterListResponse {
    pub action: CharacterListAction,
    pub result: CharacterListResult,
}

fn track_result(response: &CharacterListResponse, ctx: &SerdeContext) -> Result<(), SerializationError> {
    let kind = match response.action {
        CharacterListAction::List => CharacterListRequestType::CharacterList,
        CharacterListAction::ShowJobSpread => CharacterListRequestType::ShowSpread,
        _ => CharacterListRequestType::Empty,
    };
    ctx.set(kind);
    Ok(())
}

fn unset_result(_: &CharacterListResponse, ctx: &SerdeContext) -> Result<(), SerializationError> {
    ctx.unset::<CharacterListRequestType>();
    Ok(())
}

impl CharacterListResponse {
    pub fn new(action: CharacterListAction, result: CharacterListResult) -> Self {
        CharacterListResponse { action, result }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7007)]
pub struct CharacterListRequest {
    pub action: CharacterListRequestAction,
}

#[test]
fn native_job_selection_roundtrip() {
    let ctx = SerdeContext::default();
    let read = |mut input: &[u8]| CharacterListRequest::read_from(&mut input, &ctx).unwrap().action;
    assert!(matches!(read(&[9]), CharacterListRequestAction::ShowJobSpread));
    for job in [1u8, 2] {
        let mut wire = b"\x10\x09\x00GuildTest".to_vec();
        assert!(CharacterListRequest::read_from(&mut &wire[..], &ctx).is_err());
        wire.push(job);
        let mut input = &wire[..];
        let packet = CharacterListRequest::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        assert!(matches!(&packet.action, CharacterListRequestAction::AssignJob { character_name, job: j }
            if character_name == "GuildTest" && *j == job));
        let mut out = bytes::BytesMut::new();
        packet.write_to(&mut out, &ctx).unwrap();
        assert_eq!(&out[..], &wire[..]);
    }
    for (result, expected) in [
        (CharacterListResult::ok(CharacterListContent::Empty), &[16, 1][..]),
        (CharacterListResult::error(CharacterListError::JobConfirmationFailed), &[16, 2, 31, 4][..]),
    ] {
        let mut out = bytes::BytesMut::new();
        CharacterListResponse::new(CharacterListAction::AssignJob, result).write_to(&mut out, &ctx).unwrap();
        assert_eq!(&out[..], expected);
    }
}

#[derive(Clone, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7001)]
pub struct CharacterJoinRequest {
    pub character_name: String,
}
crate::typed_text::read_typed!(CharacterJoinRequest { character_name: TypedText });

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB001)]
pub struct CharacterJoinResponse {
    pub result: CharacterJoinResult,
}

impl CharacterJoinResponse {
    pub fn success() -> Self {
        CharacterJoinResponse {
            result: CharacterJoinResult::Success,
        }
    }

    pub fn error(error: CharacterListError) -> Self {
        CharacterJoinResponse {
            result: CharacterJoinResult::Failure { error },
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x303D)]
pub struct CharacterStatsMessage {
    pub phys_attack_min: u32,
    pub phys_attack_max: u32,
    pub mag_attack_min: u32,
    pub mag_attack_max: u32,
    pub phys_defense: u16,
    pub mag_defense: u16,
    pub hit_rate: u16,
    pub parry_rate: u16,
    pub max_hp: u32,
    pub max_mp: u32,
    pub strength: u16,
    pub intelligence: u16,
}

impl CharacterStatsMessage {
    pub fn new(
        phys_attack_min: u32,
        phys_attack_max: u32,
        mag_attack_min: u32,
        mag_attack_max: u32,
        phys_defense: u16,
        mag_defense: u16,
        hit_rate: u16,
        parry_rate: u16,
        max_hp: u32,
        max_mp: u32,
        strength: u16,
        intelligence: u16,
    ) -> Self {
        CharacterStatsMessage {
            phys_attack_min,
            phys_attack_max,
            mag_attack_min,
            mag_attack_max,
            phys_defense,
            mag_defense,
            hit_rate,
            parry_rate,
            max_hp,
            max_mp,
            strength,
            intelligence,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x3601)]
pub struct UnknownPacket {
    pub unknown_1: u8,
    #[silkroad(size = 4)]
    pub unknown_2: Vec<UnknownPacketInner>,
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Debug)]
pub struct UnknownPacketInner {
    unknown: u32,
    unknown_2: Option<u32>,
}

impl Default for UnknownPacket {
    fn default() -> Self {
        UnknownPacket::new()
    }
}

impl UnknownPacket {
    pub fn new() -> Self {
        UnknownPacket {
            unknown_1: 4,
            unknown_2: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB602)]
pub struct UnknownPacket2 {
    pub unknown_1: u8,
    pub id: u32,
    pub unknown_2: u32,
}

impl UnknownPacket2 {
    pub fn new(id: u32) -> Self {
        UnknownPacket2 {
            unknown_1: 1,
            id,
            unknown_2: 0,
        }
    }
}

pub const MACRO_POTION: u8 = 1;
pub const MACRO_SKILL: u8 = 2;
pub const MACRO_HUNT: u8 = 4;

#[derive(Deserialize, Serialize, ByteSize, Clone, Packet, Debug)]
#[packet(opcode = 0x3555)]
pub enum MacroStatus {
    #[silkroad(value = 0)]
    Possible(u8, Vec<MacroSection>),
    #[silkroad(value = 1)]
    Disabled(String, String, u8),
    #[silkroad(value = 2)]
    Update(u8),
}

#[derive(Clone, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x7554)]
pub enum MacroRequest {
    SwitchOnOff {
        section: u8,
        enabled: u8,
    },
    SaveConfig {
        section: u8,
        config_bytes: Vec<u8>,
    },
    Other {
        action: u8,
        payload: Vec<u8>,
    },
}

impl ByteSize for MacroRequest {
    fn byte_size(&self) -> usize {
        match self {
            Self::SwitchOnOff { .. } => 3,
            Self::SaveConfig { config_bytes, .. } => 2 + config_bytes.len(),
            Self::Other { payload, .. } => 1 + payload.len(),
        }
    }
}

impl Serialize for MacroRequest {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        match self {
            Self::SwitchOnOff { section, enabled } => {
                0u8.write_to(writer, ctx)?;
                section.write_to(writer, ctx)?;
                enabled.write_to(writer, ctx)?;
            },
            Self::SaveConfig { section, config_bytes } => {
                1u8.write_to(writer, ctx)?;
                section.write_to(writer, ctx)?;
                writer.extend_from_slice(config_bytes);
            },
            Self::Other { action, payload } => {
                action.write_to(writer, ctx)?;
                writer.extend_from_slice(payload);
            },
        }
        Ok(())
    }
}

impl Deserialize for MacroRequest {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let action = u8::read_from(reader, ctx)?;
        match action {
            0 => {
                let section = u8::read_from(reader, ctx)?;
                let enabled = u8::read_from(reader, ctx)?;
                Ok(Self::SwitchOnOff { section, enabled })
            },
            1 => {
                let section = u8::read_from(reader, ctx)?;
                let mut config_bytes = Vec::new();
                let _ = reader.read_to_end(&mut config_bytes);
                Ok(Self::SaveConfig { section, config_bytes })
            },
            other => {
                let mut payload = Vec::new();
                let _ = reader.read_to_end(&mut payload);
                Ok(Self::Other { action: other, payload })
            },
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB554)]
pub enum MacroResponse {
    #[silkroad(value = 0)]
    SwitchOnOff {
        section: u8,
        result: u16,
        enabled: u8,
    },
    #[silkroad(value = 1)]
    SaveConfig {
        section: u8,
        result: u16,
    },
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x34c6)]
pub struct FinishLoading;

pub trait CharacterPacketRegistryExt {
    fn register_character_packets(self) -> Self;
}

impl CharacterPacketRegistryExt for PacketRegistryBuilder {
    fn register_character_packets(self) -> Self {
        self.register::<CharacterListRequest>()
            .register::<CharacterJoinRequest>()
            .register::<FinishLoading>()
            .register::<CharacterListResponse>()
            .register::<CharacterJoinResponse>()
            .register::<CharacterStatsMessage>()
            .register::<crate::titles::TitleUpdate>()
            .register::<crate::titles::TitleResponse>()
            .register::<MacroStatus>()
            .register::<MacroRequest>()
            .register::<MacroResponse>()
    }
}

#[test]
fn a_roster_avatar_entry_has_a_byte_after_its_id() {
    use skrillax_serde::{SerdeContext, Serialize};
    let mut wire = bytes::BytesMut::new();
    CharacterListAvatarItem::new(23293, 7).write_to(&mut wire, &SerdeContext::default()).unwrap();
    assert_eq!(&wire[..], &[0xFD, 0x5A, 0, 0, 7]);
}
