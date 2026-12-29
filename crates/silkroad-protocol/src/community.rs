use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x747D)]
pub struct MentorPageRequest {
    pub page: u8,
}

// 1.696 DE5150 reads success, page count, zero-based current page and
// entry count. The rows come from the academies that look for members.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB47D)]
pub struct MentorPageResponse {
    result: u8,
    pub pages: u8,
    pub page: u8,
    pub rows: Vec<crate::academy::AcademyListing>,
}

impl MentorPageResponse {
    pub fn empty() -> Self {
        Self::page(0, 0, Vec::new())
    }

    pub fn page(pages: u8, page: u8, rows: Vec<crate::academy::AcademyListing>) -> Self {
        Self { result: 1, pages, page, rows }
    }
}

#[test]
fn empty_mentor_page_has_no_phantom_row() {
    let mut bytes = bytes::BytesMut::new();
    let ctx = SerdeContext::default();
    let mut input = &[7u8][..];
    assert_eq!(MentorPageRequest::read_from(&mut input, &ctx).unwrap().page, 7);
    MentorPageResponse::empty().write_to(&mut bytes, &ctx).unwrap();
    assert_eq!(&bytes[..], &[1, 0, 0, 0]);
}

/// The guild part of a character spawn. The client leaves the whole block out
/// of its reads when the character wears a hunter or thief outfit
/// (00A11B28, 00A0D2B0), so such a character has `hidden` set and no bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildInformation {
    pub id: u32,
    /// The title of the member. Reader 00A114E0 took the guild name before the ID.
    pub name: String,
    pub last_icon_rev: u32,
    pub union_id: u32,
    pub last_union_icon_rev: u32,
    pub is_friendly: u8,
    pub siege_unknown: u8,
    pub hidden: bool,
}

/// Set while reading a spawn whose equipment contains such an outfit.
#[derive(Clone, Copy)]
pub(crate) struct OutfitSeen;

#[derive(Serialize, Deserialize, ByteSize)]
struct GuildBlock {
    id: u32,
    name: String,
    last_icon_rev: u32,
    union_id: u32,
    last_union_icon_rev: u32,
    is_friendly: u8,
    siege_unknown: u8,
}

impl GuildInformation {
    fn block(&self) -> Option<GuildBlock> {
        (!self.hidden).then(|| GuildBlock {
            id: self.id,
            name: self.name.clone(),
            last_icon_rev: self.last_icon_rev,
            union_id: self.union_id,
            last_union_icon_rev: self.last_union_icon_rev,
            is_friendly: self.is_friendly,
            siege_unknown: self.siege_unknown,
        })
    }
}

impl ByteSize for GuildInformation {
    fn byte_size(&self) -> usize {
        self.block().map_or(0, |block| block.byte_size())
    }
}

impl Serialize for GuildInformation {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.block().map_or(Ok(()), |block| block.write_to(writer, ctx))
    }
}

impl Deserialize for GuildInformation {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        if ctx.get::<OutfitSeen>().is_some() {
            ctx.unset::<OutfitSeen>();
            return Ok(Self { hidden: true, ..Self::empty() });
        }
        let block = GuildBlock::read_from(reader, ctx)?;
        Ok(Self {
            id: block.id,
            name: block.name,
            last_icon_rev: block.last_icon_rev,
            union_id: block.union_id,
            last_union_icon_rev: block.last_union_icon_rev,
            is_friendly: block.is_friendly,
            siege_unknown: block.siege_unknown,
            hidden: false,
        })
    }
}

impl GuildInformation {
    /// 00A114E0 hands the last byte to 00A12BB0, as 30FF does with the role.
    pub fn with_role(self, role: u8) -> Self {
        Self { siege_unknown: role, ..self }
    }

    pub fn new(
        id: u32,
        name: String,
        last_icon_rev: u32,
        union_id: u32,
        last_union_icon_rev: u32,
        is_friendly: u8,
    ) -> Self {
        GuildInformation {
            id,
            name,
            last_icon_rev,
            union_id,
            last_union_icon_rev,
            is_friendly,
            siege_unknown: 0,
            hidden: false,
        }
    }

    pub fn empty() -> Self {
        Self::new(0, "".to_string(), 0, 0, 0, 0)
    }
}

impl Default for GuildInformation {
    fn default() -> Self {
        Self::empty()
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FriendListGroup {
    pub id: u16,
    // 711F30 reads group names with 6F8080 (UTF-16), player names with 6D7650.
    #[silkroad(size = 2)]
    pub name: String,
}

impl FriendListGroup {
    pub fn new(id: u16, name: String) -> Self {
        FriendListGroup { id, name }
    }

    pub fn not_assigned() -> Self {
        Self::new(0, "N/A".to_string())
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct FriendListEntry {
    pub char_id: u32,
    pub name: String,
    pub char_model: u32,
    pub group_id: u16,
    pub offline: bool,
}

impl FriendListEntry {
    pub fn new(char_id: u32, name: String, char_model: u32, group_id: u16, offline: bool) -> Self {
        FriendListEntry {
            char_id,
            name,
            char_model,
            group_id,
            offline,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x3305)]
pub struct FriendListInfo {
    pub groups: Vec<FriendListGroup>,
    pub friends: Vec<FriendListEntry>,
}

impl FriendListInfo {
    pub fn new(groups: Vec<FriendListGroup>, friends: Vec<FriendListEntry>) -> Self {
        FriendListInfo { groups, friends }
    }
}

#[derive(Clone, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x7302)]
pub struct AddFriend {
    pub name: String,
}
crate::typed_text::read_typed!(AddFriend { name: TypedText });

#[derive(Clone, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x7310)]
pub struct CreateFriendGroup {
    #[silkroad(size = 2)]
    pub name: String,
}

#[derive(Clone, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x7304)]
pub struct DeleteFriend {
    pub friend_character_id: u32,
}
// DC5390 stores the two opaque words for the answer written by D47290.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7302)]
pub struct FriendInvite {
    pub request: u32,
    pub sender: u32,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3303)]
pub struct FriendAnswer {
    pub request: u32,
    pub sender: u32,
    pub accept: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7311)]
pub struct DeleteFriendGroup {
    pub group: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7312)]
pub struct MoveFriend {
    pub character: u32,
    pub group: u16,
}

#[derive(Clone, Debug)]
pub enum FriendCommand {
    Add(AddFriend),
    Answer(FriendAnswer),
    Remove(DeleteFriend),
    CreateGroup(CreateFriendGroup),
    RemoveGroup(DeleteFriendGroup),
    Move(MoveFriend),
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3B07)]
pub enum FriendUpdate {
    #[silkroad(value = 2)]
    Added { character: u32, name: String, model: u32 },
    #[silkroad(value = 3)]
    Removed { character: u32 },
    #[silkroad(value = 4)]
    Presence { character: u32, offline: bool },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB302)]
pub enum AddFriendReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure {
        reason: u16,
        #[silkroad(when = "reason == 25611")]
        refusal: Option<FriendRefusal>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct FriendRefusal {
    pub kind: u8,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB304)]
pub enum DeleteFriendReply {
    #[silkroad(value = 1)]
    Success { character: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB310)]
pub enum CreateGroupReply {
    #[silkroad(value = 1)]
    Success {
        #[silkroad(size = 2)]
        name: String,
        group: u16,
    },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB311)]
pub enum DeleteGroupReply {
    #[silkroad(value = 1)]
    Success { group: u16 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB312)]
pub enum MoveFriendReply {
    #[silkroad(value = 1)]
    Success { character: u32, group: u16 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

pub trait CommunityPacketRegistryExt {
    fn register_community_packets(self) -> Self;
}

impl CommunityPacketRegistryExt for PacketRegistryBuilder {
    fn register_community_packets(self) -> Self {
        crate::academy::register(self)
            .register::<FriendListInfo>()
            .register_incoming::<MentorPageRequest>()
            .register_outgoing::<MentorPageResponse>()
            .register_incoming::<AddFriend>()
            .register_outgoing::<FriendInvite>()
            .register_incoming::<FriendAnswer>()
            .register_incoming::<CreateFriendGroup>()
            .register_incoming::<DeleteFriend>()
            .register_incoming::<DeleteFriendGroup>()
            .register_incoming::<MoveFriend>()
            .register_outgoing::<FriendUpdate>()
            .register_outgoing::<AddFriendReply>()
            .register_outgoing::<DeleteFriendReply>()
            .register_outgoing::<CreateGroupReply>()
            .register_outgoing::<DeleteGroupReply>()
            .register_outgoing::<MoveFriendReply>()
    }
}

#[cfg(test)]
mod friend_tests {
    use super::*;
    #[test]
    fn group_names_are_wide_and_names_of_players_are_narrow() {
        let ctx = SerdeContext::default();
        let mut b = bytes::BytesMut::new();
        FriendListInfo::new(
            vec![FriendListGroup::new(7, "A中".into())],
            vec![FriendListEntry::new(23, "P".into(), 1907, 7, true)],
        ).write_to(&mut b, &ctx).unwrap();
        assert_eq!(&b[..], &[1,7,0,2,0,65,0,0x2d,0x4e,1,23,0,0,0,1,0,80,115,7,0,0,7,0,1]);
        let mut payload = &b[..];
        let info = FriendListInfo::read_from(&mut payload, &ctx).unwrap();
        assert!(payload.is_empty());
        assert_eq!(info.groups[0].name, "A中");
        assert!(info.friends[0].offline);
        b.clear();
        AddFriendReply::Failure{reason:0x640b,refusal:Some(FriendRefusal{kind:0,name:"P".into()})}
            .write_to(&mut b,&ctx).unwrap();
        assert_eq!(&b[..], &[2,11,100,0,1,0,80]);
        b.clear();
        FriendUpdate::Presence{character:23,offline:false}.write_to(&mut b,&ctx).unwrap();
        assert_eq!(&b[..], &[4,23,0,0,0,0]);
    }
}
