//! Local test protocol. Never advertise these packets to a native client.
use skrillax_packet::Packet;
use skrillax_serde::*;

pub const REFRESH: u8 = 0;
pub const FOUND: u8 = 1;
pub const JOIN: u8 = 2;
pub const GRADUATE: u8 = 3;
pub const LEAVE: u8 = 4;
pub const OPEN: u8 = 5;
pub const PAUSE: u8 = 6;
pub const CLOSE: u8 = 7;
pub const FEE: u64 = 100_000;
pub const APPRENTICE: u8 = 1;
pub const ASSISTANT: u8 = 2;
pub const GUARDIAN: u8 = 3;
pub const PAGE_SIZE: usize = 8;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7f72)]
pub struct AcademyRequest {
    pub op: u8,
    pub academy: u32,
    pub page: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Default, PartialEq, Eq)]
pub struct Student {
    pub name: String,
    pub level: u8,
    pub entry: u8,
    pub role: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Default, PartialEq, Eq)]
pub struct Listing {
    pub academy: u32,
    pub guardian: String,
    pub honor: u32,
    pub apprentices: u8,
    pub assistants: u8,
    pub recruiting: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, Default, PartialEq, Eq)]
#[packet(opcode = 0xbf72)]
pub struct AcademyState {
    pub valid: bool,
    pub status: String,
    pub academy: u32,
    pub role: u8,
    pub recruiting: bool,
    pub honor: u32,
    pub graduates: u32,
    pub page: u8,
    pub more: bool,
    pub roster: Vec<Student>,
    pub listings: Vec<Listing>,
}

#[test]
fn academy_snapshot_round_trip() {
    let state = AcademyState {
        honor: 300,
        roster: vec![Student {
            name: "Archer".into(),
            level: 40,
            entry: 10,
            role: APPRENTICE,
        }],
        listings: vec![Listing {
            academy: 7,
            recruiting: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let ctx = SerdeContext::default();
    let mut bytes = bytes::BytesMut::new();
    state.write_to(&mut bytes, &ctx).unwrap();
    let mut input = &bytes[..];
    assert_eq!(AcademyState::read_from(&mut input, &ctx).unwrap(), state);
    assert!(input.is_empty());
}
