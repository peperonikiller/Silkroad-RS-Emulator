//! 1.696 union party: up to four parties under one host party. Requests
//! 0xd49260, 0xd497a0 and 0xd49c60, answers 0xdb8dc0, 0xdbccf0 and 0xdbd560,
//! roster 0xdca2a0 and changes 0xdbfc00.
use crate::party::{PartyMember, PartyPosition, PartyUpdate};
use bytes::BytesMut;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7597)]
pub struct UnionCreateRequest {
    pub target: u32,
    /// Bits 1, 2 and 8.
    pub options: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7598)]
pub struct UnionInviteRequest {
    pub target: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7599)]
pub struct UnionLeaveRequest;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum UnionResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB597)]
pub struct UnionCreateResponse(pub UnionResult);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB598)]
pub struct UnionInviteResponse(pub UnionResult);

/// For the leader who answered the invitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB59A)]
pub struct UnionJoinResponse(pub UnionResult);

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct UnionParty {
    /// 2 announces the fields below.
    pub mask: u8,
    pub party: u32,
    pub leader_uid: u32,
    pub settings: u8,
    pub members: Vec<PartyMember>,
}

/// The reader skips members that it already lists, so this can be repeated.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x359C)]
pub struct UnionSnapshot {
    /// 1 announces the union and 2 the parties.
    pub mask: u8,
    pub union: u32,
    pub host_party: u32,
    pub options: u8,
    pub parties: Vec<UnionParty>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum UnionUpdate {
    #[silkroad(value = 0x1f)]
    Dissolve { union: u32, reason: u16 },
    #[silkroad(value = 0x20)]
    PartyJoined { party: UnionParty },
    #[silkroad(value = 0x21)]
    MemberJoined { union: u32, party: u32, member: PartyMember },
    #[silkroad(value = 0x22)]
    PartyLeft { union: u32, party: u32, reason: u16 },
    #[silkroad(value = 0x23)]
    MemberLeft { union: u32, party: u32, uid: u32, reason: u16 },
    #[silkroad(value = 0x25)]
    HostChanged { union: u32, leader_uid: u32 },
    /// The mask is 0x22: level and position.
    #[silkroad(value = 0x27)]
    MemberMoved { union: u32, party: u32, uid: u32, mask: u8, level: u8, position: PartyPosition },
    #[silkroad(value = 0x28)]
    LeaderChanged { union: u32, party: u32, leader_uid: u32 },
}

/// One opcode carries the changes of the own party and those of the union. The
/// first byte tells them apart, so nothing else is written around them.
#[derive(Clone, Debug, Packet)]
#[packet(opcode = 0x3864)]
pub enum GroupUpdate {
    Party(PartyUpdate),
    Union(UnionUpdate),
}

impl Serialize for GroupUpdate {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        match self {
            Self::Party(update) => update.write_to(writer, ctx),
            Self::Union(update) => update.write_to(writer, ctx),
        }
    }
}

impl ByteSize for GroupUpdate {
    fn byte_size(&self) -> usize {
        match self {
            Self::Party(update) => update.byte_size(),
            Self::Union(update) => update.byte_size(),
        }
    }
}

impl From<PartyUpdate> for GroupUpdate {
    fn from(update: PartyUpdate) -> Self {
        Self::Party(update)
    }
}

impl From<UnionUpdate> for GroupUpdate {
    fn from(update: UnionUpdate) -> Self {
        Self::Union(update)
    }
}

pub(crate) fn register(builder: PacketRegistryBuilder) -> PacketRegistryBuilder {
    builder
        .register_incoming::<UnionCreateRequest>()
        .register_incoming::<UnionInviteRequest>()
        .register_incoming::<UnionLeaveRequest>()
        .register_outgoing::<UnionCreateResponse>()
        .register_outgoing::<UnionInviteResponse>()
        .register_outgoing::<UnionJoinResponse>()
        .register_outgoing::<UnionSnapshot>()
        .register_outgoing::<GroupUpdate>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Debug;

    fn bytes(value: &impl Serialize) -> Vec<u8> {
        let mut out = BytesMut::new();
        value.write_to(&mut out, &SerdeContext::default()).unwrap();
        assert_eq!(value.byte_size(), out.len());
        out.to_vec()
    }

    fn read<T: Deserialize + Debug>(mut data: &[u8]) -> T {
        let value = T::read_from(&mut data, &SerdeContext::default()).unwrap();
        assert!(data.is_empty());
        value
    }

    fn position() -> PartyPosition {
        PartyPosition { region: 25255, outdoor: Some([2, 3, -4]), dungeon: None, world_layer: 1 }
    }

    const POSITION: [u8; 12] = [0xa7, 0x62, 2, 0, 3, 0, 0xfc, 0xff, 1, 0, 0, 0];

    fn member() -> PartyMember {
        PartyMember {
            mask: 0xff,
            uid: 7,
            name: "A".into(),
            model: 1907,
            level: 9,
            vitals: 0xaa,
            position: position(),
            guild: String::new(),
            status: Some(4),
            masteries: [0x102, 0],
        }
    }

    fn member_bytes() -> Vec<u8> {
        let mut out = vec![0xff, 7, 0, 0, 0, 1, 0, b'A', 0x73, 7, 0, 0, 9, 0xaa];
        out.extend(POSITION);
        out.extend([0, 0, 4, 2, 1, 0, 0, 0, 0, 0, 0]);
        out
    }

    fn join(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn requests_match_the_client_writers() {
        // 0xd49260, 0xd497a0 and 0xd49c60.
        let create: UnionCreateRequest = read(&[1, 2, 3, 4, 0x0b]);
        assert_eq!((create.target, create.options), (0x0403_0201, 0x0b));
        assert_eq!(read::<UnionInviteRequest>(&[1, 2, 3, 4]).target, 0x0403_0201);
        read::<UnionLeaveRequest>(&[]);
    }

    #[test]
    fn answers_and_invitations_match_the_client_readers() {
        // 0xdb8dc0, 0xdbccf0 and 0xdbd560.
        assert_eq!(bytes(&UnionCreateResponse(UnionResult::Success)), [1]);
        assert_eq!(bytes(&UnionInviteResponse(UnionResult::Failure { reason: 0x2c80 })), [2, 0x80, 0x2c]);
        assert_eq!(bytes(&UnionJoinResponse(UnionResult::Success)), [1]);
        use crate::party::PartyInvitation;
        assert_eq!(bytes(&PartyInvitation::UnionCreate { inviter: 7, options: 3 }), [12, 7, 0, 0, 0, 3]);
        assert_eq!(bytes(&PartyInvitation::UnionInvite { inviter: 7, options: 3 }), [13, 7, 0, 0, 0, 3]);
    }

    #[test]
    fn the_roster_matches_the_client_reader() {
        // 0xdca2a0.
        let party = UnionParty { mask: 2, party: 5, leader_uid: 7, settings: 3, members: vec![member()] };
        let party_bytes = join(&[&[2, 5, 0, 0, 0, 7, 0, 0, 0, 3, 1], &member_bytes()]);
        let snapshot = UnionSnapshot { mask: 3, union: 1, host_party: 5, options: 8, parties: vec![party.clone()] };
        assert_eq!(bytes(&snapshot), join(&[&[3, 1, 0, 0, 0, 5, 0, 0, 0, 8, 1], &party_bytes]));
        // 0xdbfc00, 0x20.
        let joined = GroupUpdate::from(UnionUpdate::PartyJoined { party });
        assert_eq!(bytes(&joined), join(&[&[0x20], &party_bytes]));
    }

    #[test]
    fn changes_match_the_client_reader() {
        // 0xdbfc00.
        let ids = [1, 0, 0, 0, 5, 0, 0, 0];
        let (union, party) = (1, 5);
        for (update, expected) in [
            (UnionUpdate::Dissolve { union, reason: 0x2c8d }, vec![0x1f, 1, 0, 0, 0, 0x8d, 0x2c]),
            (UnionUpdate::MemberJoined { union, party, member: member() }, join(&[&[0x21], &ids, &member_bytes()])),
            (UnionUpdate::PartyLeft { union, party, reason: 0x2c8f }, join(&[&[0x22], &ids, &[0x8f, 0x2c]])),
            (UnionUpdate::MemberLeft { union, party, uid: 7, reason: 4 }, join(&[&[0x23], &ids, &[7, 0, 0, 0, 4, 0]])),
            (UnionUpdate::HostChanged { union, leader_uid: 7 }, vec![0x25, 1, 0, 0, 0, 7, 0, 0, 0]),
            (
                UnionUpdate::MemberMoved { union, party, uid: 7, mask: 0x22, level: 9, position: position() },
                join(&[&[0x27], &ids, &[7, 0, 0, 0, 0x22, 9], &POSITION]),
            ),
            (UnionUpdate::LeaderChanged { union, party, leader_uid: 7 }, join(&[&[0x28], &ids, &[7, 0, 0, 0]])),
        ] {
            assert_eq!(bytes(&GroupUpdate::from(update)), expected);
        }
    }

    #[test]
    fn party_changes_keep_their_bytes() {
        let update = PartyUpdate::SetLeader { uid: 7 };
        assert_eq!(bytes(&GroupUpdate::from(update.clone())), bytes(&update));
    }
}
