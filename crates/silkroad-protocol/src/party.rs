use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};
use skrillax_stream::registry::PacketRegistryBuilder;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7060)]
pub struct PartyCreateRequest {
    pub target: u32,
    pub settings: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7062)]
pub struct PartyInviteRequest {
    pub target: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7061)]
pub struct PartyLeaveRequest;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7063)]
pub struct PartyKickRequest {
    pub target: u32,
}

/// Reader 00D9D790, "Item [%s %d pieces]is distributed to [%s]." The width of
/// the amount depends on the item. The client stops at an assertion when a
/// single item does not say 1 (00D9D948). For gold it prints
/// "[%d]gold is distributed to [%s]." (00D9D876).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x3068)]
pub struct PartyLoot {
    /// The member who got the item, by its number in the world.
    pub member: u32,
    pub item: u32,
    pub amount: LootAmount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LootAmount {
    /// Second type number 3 (006E3060).
    Stack(u16),
    Single,
    Gold(u32),
}

impl ByteSize for PartyLoot {
    fn byte_size(&self) -> usize {
        8 + match self.amount {
            LootAmount::Stack(_) => 2,
            LootAmount::Single => 1,
            LootAmount::Gold(_) => 4,
        }
    }
}

impl Serialize for PartyLoot {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.member.write_to(writer, ctx)?;
        self.item.write_to(writer, ctx)?;
        match self.amount {
            LootAmount::Stack(count) => count.write_to(writer, ctx),
            LootAmount::Single => 1u8.write_to(writer, ctx),
            LootAmount::Gold(amount) => amount.write_to(writer, ctx),
        }
    }
}

/// For test clients. The width tells the kind of the item.
impl Deserialize for PartyLoot {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let (member, item) = (u32::read_from(reader, ctx)?, u32::read_from(reader, ctx)?);
        let mut rest = Vec::new();
        while let Ok(byte) = u8::read_from(reader, ctx) {
            rest.push(byte);
        }
        let amount = match rest[..] {
            [a, b, c, d] => LootAmount::Gold(u32::from_le_bytes([a, b, c, d])),
            [low, high] => LootAmount::Stack(u16::from_le_bytes([low, high])),
            _ => LootAmount::Single,
        };
        Ok(Self { member, item, amount })
    }
}

// Local 1.696 appointment dialog (0xF38080 -> 0xF38EC0): the target is a
// party member's in-world UID, not the persistent character ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706E)]
pub struct PartyAppointRequest {
    pub target: u32,
}

// 0xDBEEB0 reads the two-byte result code on both branches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB06E)]
pub enum PartyAppointResponse {
    #[silkroad(value = 1)]
    Success { code: u16 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

// The two directions share an opcode. Only the client answer is registered for reading.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3080)]
pub enum PartyInvitation {
    #[silkroad(value = 1)]
    Exchange { inviter: u32 },
    #[silkroad(value = 2)]
    Create { inviter: u32, settings: u8 },
    #[silkroad(value = 3)]
    Join { inviter: u32, settings: u8 },
    #[silkroad(value = 4)]
    Resurrection { inviter: u32 },
    /// 1.696 at 00DC2CB2 asks for consent to the special resurrection's mutation.
    #[silkroad(value = 8)]
    SpecialResurrection { inviter: u32 },
    #[silkroad(value = 5)]
    Guild { uid: u32, sender: String, guild: String },
    /// The guardian must be in view of the invited player.
    #[silkroad(value = 9)]
    Academy { inviter: u32, name: String },
    #[silkroad(value = 12)]
    UnionCreate { inviter: u32, options: u8 },
    #[silkroad(value = 13)]
    UnionInvite { inviter: u32, options: u8 },
    // 00DC2A3E reads nothing after the ID of the asking guild master.
    #[silkroad(value = 6)]
    Alliance { uid: u32 },
    // 00DC26D8 reads the rest with 00DB8FC0. Nobody has to be in view.
    #[silkroad(value = 10)]
    War { uid: u32, guild: String, terms: crate::guild_war::WarTerms },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3080)]
pub enum InvitationAnswer {
    #[silkroad(value = 1)]
    Accept { answer: u8 },
    #[silkroad(value = 2)]
    Decline { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB060)]
pub enum PartyCreateResponse {
    #[silkroad(value = 1)]
    Success { own_uid: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB062)]
pub enum PartyInviteResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB067)]
pub enum PartyJoinResponse {
    #[silkroad(value = 1)]
    Success { own_uid: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct PartyPosition {
    pub region: u16,
    #[silkroad(when = "region & 0x8000 == 0")]
    pub outdoor: Option<[i16; 3]>,
    #[silkroad(when = "region & 0x8000 != 0")]
    pub dungeon: Option<[i32; 3]>,
    pub world_layer: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PartyMember {
    pub mask: u8,
    pub uid: u32,
    pub name: String,
    pub model: u32,
    pub level: u8,
    pub vitals: u8,
    pub position: PartyPosition,
    pub guild: String,
    #[silkroad(when = "mask & 0x80 != 0")]
    pub status: Option<u8>,
    pub masteries: [u32; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3065)]
pub struct PartySnapshot {
    pub mask: u8,
    pub id: u32,
    pub leader_uid: u32,
    pub settings: u8,
    pub members: Vec<PartyMember>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3864)]
pub enum PartyUpdate {
    #[silkroad(value = 1)]
    Disband { reason: u16 },
    #[silkroad(value = 2)]
    Add { member: PartyMember },
    #[silkroad(value = 3)]
    Remove { uid: u32, reason: u8 },
    #[silkroad(value = 6)]
    Refresh {
        uid: u32,
        mask: u8,
        level: u8,
        vitals: u8,
        position: PartyPosition,
    },
    #[silkroad(value = 9)]
    SetLeader { uid: u32 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706C)]
pub struct PartyMatchingListRequest {
    pub page: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PartyMatchingSettings {
    pub settings: u8,
    pub purpose: u8,
    pub min_level: u8,
    pub max_level: u8,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PartyMatchingForm {
    pub listing: u32,
    pub party: u32,
    pub details: PartyMatchingSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7069)]
pub struct PartyMatchingPublish {
    pub form: PartyMatchingForm,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706A)]
pub struct PartyMatchingEdit {
    pub form: PartyMatchingForm,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB069)]
pub struct PartyMatchingPublished {
    pub result: PartyMatchingFormResult,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB06A)]
pub struct PartyMatchingEdited {
    pub result: PartyMatchingFormResult,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum PartyMatchingFormResult {
    #[silkroad(value = 1)]
    Success { form: PartyMatchingForm },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706B)]
pub struct PartyMatchingDelete {
    pub listing: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB06B)]
pub enum PartyMatchingDeleted {
    #[silkroad(value = 1)]
    Success { listing: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PartyMatchingEntry {
    pub listing: u32,
    // Verified in sro_client.exe v1.696 (0x00DC5A20..0x00DC5A85):
    // 0xB06C reads u32 listing (push 4), then u64 leader_id (push 8), then String leader_name.
    pub leader_character: u64,
    pub leader_name: String,
    pub country: u8,
    pub member_count: u8,
    pub details: PartyMatchingSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB06C)]
pub enum PartyMatchingList {
    #[silkroad(value = 1)]
    Success {
        page: u8,
        page_count: u8,
        entries: Vec<PartyMatchingEntry>,
    },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706D)]
pub struct PartyMatchingApply {
    pub listing: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706D)]
pub struct PartyMatchingPrompt {
    pub request: u32,
    pub applicant_uid: u32,
    pub listing: u32,
    pub masteries: [u32; 2],
    /// The window (00C08D50) shows the guild of the applicant only for 0. The
    /// server sends 1 for a job outfit, which is inferred.
    pub status: u8,
    pub applicant: PartyMember,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x308D)]
pub struct PartyMatchingAnswer {
    pub request: u32,
    pub applicant_uid: u32,
    pub answer: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB06D)]
pub enum PartyMatchingResult {
    #[silkroad(value = 1)]
    Answered { result: u16 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x706F)]
pub struct PartyMatchingInspect {
    pub listing: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB06F)]
pub enum PartyMatchingMembers {
    #[silkroad(value = 1)]
    Success { members: Vec<PartyMember> },
    #[silkroad(value = 2)]
    Unavailable,
}

pub fn register_agent_packets(builder: PacketRegistryBuilder) -> PacketRegistryBuilder {
    crate::renaming::register(crate::union_party::register(builder))
        .register_incoming::<PartyCreateRequest>()
        .register_incoming::<PartyInviteRequest>()
        .register_incoming::<PartyLeaveRequest>()
        .register_incoming::<PartyKickRequest>()
        .register_incoming::<PartyAppointRequest>()
        .register_incoming::<InvitationAnswer>()
        .register_incoming::<PartyMatchingListRequest>()
        .register_incoming::<PartyMatchingPublish>()
        .register_incoming::<PartyMatchingEdit>()
        .register_incoming::<PartyMatchingDelete>()
        .register_incoming::<PartyMatchingApply>()
        .register_incoming::<PartyMatchingAnswer>()
        .register_incoming::<PartyMatchingInspect>()
        .register_outgoing::<PartyInvitation>()
        .register_outgoing::<PartyCreateResponse>()
        .register_outgoing::<PartyInviteResponse>()
        .register_outgoing::<PartyJoinResponse>()
        .register_outgoing::<PartyAppointResponse>()
        .register_outgoing::<PartySnapshot>()
        .register_outgoing::<PartyLoot>()
        .register_outgoing::<PartyMatchingList>()
        .register_outgoing::<PartyMatchingPublished>()
        .register_outgoing::<PartyMatchingEdited>()
        .register_outgoing::<PartyMatchingDeleted>()
        .register_outgoing::<PartyMatchingPrompt>()
        .register_outgoing::<PartyMatchingResult>()
        .register_outgoing::<PartyMatchingMembers>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_serde::SerdeContext;

    #[test]
    fn v1696_special_resurrection_uses_the_shared_invitation_answer() {
        let ctx = SerdeContext::default();
        let inviter = 0x12345678;
        for (prompt, kind) in [
            (PartyInvitation::Resurrection { inviter }, 4),
            (PartyInvitation::SpecialResurrection { inviter }, 8),
        ] {
            let mut bytes = bytes::BytesMut::new();
            prompt.write_to(&mut bytes, &ctx).unwrap();
            assert_eq!(bytes.as_ref(), &[kind, 0x78, 0x56, 0x34, 0x12]);
        }

        // 0086614B and 00866172 write 01 followed by the dialog result, even for No.
        for result in [0u8, 1] {
            let wire = [1, result];
            let mut input = &wire[..];
            let reply = InvitationAnswer::read_from(&mut input, &ctx).unwrap();
            assert!(matches!(reply, InvitationAnswer::Accept { answer } if answer == result));
            assert!(input.is_empty());
        }
    }

    #[test]
    fn the_width_of_shared_loot_depends_on_the_item() {
        for (amount, tail) in [
            (LootAmount::Stack(300), &[0x2c, 1][..]),
            (LootAmount::Single, &[1]),
            (LootAmount::Gold(70_000), &[0x70, 0x11, 1, 0]),
        ] {
            let loot = PartyLoot { member: 7, item: 24639, amount };
            let mut wire = bytes::BytesMut::new();
            loot.write_to(&mut wire, &SerdeContext::default()).unwrap();
            assert_eq!(wire.as_ref(), [&[7, 0, 0, 0, 0x3f, 0x60, 0, 0], tail].concat());
            assert_eq!(wire.len(), loot.byte_size());
            assert_eq!(PartyLoot::read_from(&mut &wire[..], &SerdeContext::default()).unwrap(), loot);
        }
    }

    #[test]
    fn v1696_party_leader_appointment_uses_uid_and_three_byte_result() {
        let mut buffer = bytes::BytesMut::new();
        let ctx = SerdeContext::default();
        let target = 0x0304_0506;
        PartyAppointRequest { target }.write_to(&mut buffer, &ctx).unwrap();
        assert_eq!(buffer.as_ref(), &[6, 5, 4, 3]);
        let mut input = &buffer[..];
        assert_eq!(PartyAppointRequest::read_from(&mut input, &ctx).unwrap().target, target);
        assert!(input.is_empty());
        buffer.clear();
        for (packet, expected) in [
            (PartyAppointResponse::Success { code: 0 }, [1, 0, 0]),
            (PartyAppointResponse::Failure { reason: 0x2c17 }, [2, 0x17, 0x2c]),
        ] {
            packet.write_to(&mut buffer, &ctx).unwrap();
            assert_eq!(buffer.as_ref(), expected);
            let mut input = &buffer[..];
            assert_eq!(PartyAppointResponse::read_from(&mut input, &ctx).unwrap(), packet);
            assert!(input.is_empty());
            buffer.clear();
        }
        PartyUpdate::SetLeader { uid: target }.write_to(&mut buffer, &ctx).unwrap();
        assert_eq!(buffer.as_ref(), &[9, 6, 5, 4, 3]);
    }

    #[test]
    fn v1696_party_roster_and_refresh_match_client_reads() {
        let member = PartyMember {
            mask: 0xff,
            uid: 0x01020304,
            name: "A".into(),
            model: 1907,
            level: 7,
            vitals: 0xa9,
            position: PartyPosition {
                region: 25255,
                outdoor: Some([2, 3, -4]),
                dungeon: None,
                world_layer: 1,
            },
            guild: String::new(),
            status: Some(4),
            masteries: [0x102, 0],
        };
        let mut bytes = bytes::BytesMut::new();
        let context = SerdeContext::default();
        let roster = PartySnapshot {
            mask: 3,
            id: 1,
            leader_uid: member.uid,
            settings: 4,
            members: vec![member.clone()],
        };
        roster.write_to(&mut bytes, &context).unwrap();
        assert_eq!(
            bytes.as_ref(),
            &[
                3, 1, 0, 0, 0, 4, 3, 2, 1, 4, 1, 0xff, 4, 3, 2, 1, 1, 0, b'A', 0x73, 7, 0, 0, 7, 0xa9, 0xa7, 0x62, 2,
                0, 3, 0, 0xfc, 0xff, 1, 0, 0, 0, 0, 0, 4, 2, 1, 0, 0, 0, 0, 0, 0,
            ]
        );
        bytes.clear();
        let change = PartyUpdate::Refresh {
            uid: member.uid,
            mask: 0x26,
            level: member.level,
            vitals: member.vitals,
            position: member.position,
        };
        change.write_to(&mut bytes, &context).unwrap();
        assert_eq!(
            bytes.as_ref(),
            &[6, 4, 3, 2, 1, 0x26, 7, 0xa9, 0xa7, 0x62, 2, 0, 3, 0, 0xfc, 0xff, 1, 0, 0, 0]
        );
    }

    #[test]
    fn v1696_party_matching_entry_uses_u64_leader_id() {
        let entry = PartyMatchingEntry {
            listing: 1,
            leader_character: 42,
            leader_name: "Test".into(),
            country: 0,
            member_count: 1,
            details: PartyMatchingSettings {
                settings: 4,
                purpose: 0,
                min_level: 1,
                max_level: 110,
                title: "Hi".into(),
            },
        };
        let mut bytes = bytes::BytesMut::new();
        entry.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        // 4B listing + 8B leader_character + 2B len + 4B "Test" + 6B flags/levels + 2B len + 2B "Hi" = 28B
        assert_eq!(bytes.len(), 28);
        assert_eq!(&bytes[4..12], &42u64.to_le_bytes());
        assert_eq!(&bytes[12..18], &[4, 0, b'T', b'e', b's', b't']);
    }
}
