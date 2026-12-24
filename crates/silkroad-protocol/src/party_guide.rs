//! Help for party members in the official 1.696 client: the location pin on
//! the map and the list of the Reverse Return window. See
//! docs/systems/party-guide.md.
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// 00F98A96.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7539)]
pub struct MapPin {
    pub region: u16,
    pub position: [f32; 3],
}

/// 00DC1CB0. The client reads and drops both answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB539)]
pub enum MapPinResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00DC1B30, for the other members.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3540)]
pub enum MapPinUpdate {
    #[silkroad(value = 1)]
    Shown { region: u16, position: [f32; 3] },
}

/// 00BAAA30 and 00DBFC00. Asks who can be reached with Reverse Return.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x759F)]
pub struct ReversePartyRequest;

/// 00DA37F0. The client looks the ID up in its party without a check, so a row
/// may only name a current member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ReversePartyMember {
    pub uid: u32,
    /// The client shows the name of this region.
    pub region: u16,
    /// The move button works unless this is zero.
    pub available: u32,
}

/// 00DA37F0. An empty list clears the window's list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB59F)]
pub enum ReversePartyList {
    #[silkroad(value = 1)]
    Success { members: Vec<ReversePartyMember> },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<MapPin>()
        .register_incoming::<ReversePartyRequest>()
        .register_outgoing::<MapPinResponse>()
        .register_outgoing::<MapPinUpdate>()
        .register_outgoing::<ReversePartyList>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec_test::exact;

    const POSITION: [u8; 12] = [0, 0, 128, 63, 0, 0, 0, 64, 0, 0, 64, 64];

    #[test]
    fn a_pin_keeps_the_layout_of_the_request() {
        let position = [1., 2., 3.];
        exact(0x7539, MapPin { region: 0x6420, position }, &[&[0x20, 0x64][..], &POSITION].concat());
        exact(0x3540, MapPinUpdate::Shown { region: 0x6420, position }, &[&[1, 0x20, 0x64][..], &POSITION].concat());
        exact(0xB539, MapPinResponse::Success, &[1]);
        exact(0xB539, MapPinResponse::Failure { code: 3 }, &[2, 3, 0]);
    }

    #[test]
    fn members_for_reverse_return() {
        exact(0x759F, ReversePartyRequest, &[]);
        let members = vec![ReversePartyMember { uid: 9, region: 0x6420, available: 1 }];
        exact(0xB59F, ReversePartyList::Success { members }, &[1, 1, 9, 0, 0, 0, 0x20, 0x64, 1, 0, 0, 0]);
        exact(0xB59F, ReversePartyList::Success { members: vec![] }, &[1, 0]);
    }
}
