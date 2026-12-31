//! Boxes that the player opens from the bag in iSRO 1.696.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// The kind of a box by the last number of its type 3/3/14/n (00885220).
pub const fn kind_of(type_id4: u8) -> Option<u8> {
    match type_id4 {
        5 => Some(1),
        6 => Some(2),
        7 => Some(3),
        11 => Some(7),
        12 => Some(8),
        // 9 is the equipment exchange ticket with the kinds 4 and 5. The
        // client has no item of this type.
        _ => None,
    }
}

/// Writers 008873E6 to 00887A31, and 00EC04DC for kind 4 with a second slot.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7680)]
pub struct OpenBoxRequest {
    pub kind: u8,
    /// Inventory slot, including the 17 equipment slots before the bag.
    pub slot: u8,
    #[silkroad(when = "kind == 4")]
    pub target: Option<u8>,
}

/// Reader 00DCAB70. It only prints the name of the item. The bag needs
/// messages of its own.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb680)]
pub enum OpenBoxReply {
    #[silkroad(value = 1)]
    Success {
        kind: u8,
        #[silkroad(when = "kind != 8")]
        item: Option<u32>,
    },
    #[silkroad(value = 2)]
    Failure { kind: u8, error: u16 },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<OpenBoxRequest>().register_outgoing::<OpenBoxReply>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(packet: &impl Serialize) -> Vec<u8> {
        let mut out = bytes::BytesMut::new();
        packet.write_to(&mut out, &SerdeContext::default()).unwrap();
        out.to_vec()
    }

    #[test]
    fn layouts_match_the_client() {
        let read = |raw: &[u8]| OpenBoxRequest::read_from(&mut &raw[..], &SerdeContext::default()).unwrap();
        assert_eq!(read(&[1, 17]), OpenBoxRequest { kind: 1, slot: 17, target: None });
        for kind in [7, 8] {
            assert_eq!(read(&[kind, 18]), OpenBoxRequest { kind, slot: 18, target: None });
        }
        assert_eq!(read(&[4, 17, 18]), OpenBoxRequest { kind: 4, slot: 17, target: Some(18) });
        assert_eq!(bytes(&OpenBoxReply::Success { kind: 1, item: Some(0x0102) }), [1, 1, 2, 1, 0, 0]);
        assert_eq!(bytes(&OpenBoxReply::Success { kind: 8, item: None }), [1, 8]);
        assert_eq!(bytes(&OpenBoxReply::Failure { kind: 7, error: 0x183e }), [2, 7, 0x3e, 0x18]);
    }
}
