//! News of iSRO 1.696 that no request asks for. A name or an item code is a byte string with
//! a u16 length. See docs/systems/announcements.md.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Reader 00DFC880. An item that the client does not know shows nothing.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x366d)]
pub enum ItemNews {
    /// "[%s] obtained [%s] in [%s]."
    #[silkroad(value = 0)]
    Found { player: String, region: u16, item: u32 },
    /// "[box] : [name] has obtained [item]". 1 is the Silkroad Box, 3 and 4 are the two boxes of
    /// equipment. The client shows nothing for another kind.
    #[silkroad(value = 1)]
    Unpacked { kind: u8, player: String, item: u32 },
}

/// "[%s][%d]has been won from Magic POP." (00DE2EE0). The client does not check the item.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3120)]
pub struct MagicPopWin {
    pub item: u32,
    pub amount: u16,
}

/// "[%s] has succeeded in augmenting [%s]'s [+%d] level." (00DF5280)
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3611)]
pub struct ReinforcementNews {
    pub player: String,
    pub item_code: String,
    pub plus: u16,
}

/// "[%s] succeeded in [%s] legend upgrade." (00DF4EB0)
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3124)]
pub struct LegendNews {
    pub player: String,
    pub item_code: String,
}

/// The effect of a potion or a cure on somebody else (00D9DDB0).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x305c)]
pub struct MedicineSeen {
    pub entity: u32,
    pub item: u32,
}

/// The effect of a capture on a monster that is still in sight (00DCCDD0). With a trap that is in
/// sight too, the client plays the effect of the trap on it instead.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x330f)]
pub struct MonsterCaptured {
    /// 0 without one. No monster of a capture quest has a trap.
    pub trap: u32,
    pub monster: u32,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_outgoing::<ItemNews>()
        .register_outgoing::<MagicPopWin>()
        .register_outgoing::<ReinforcementNews>()
        .register_outgoing::<LegendNews>()
        .register_outgoing::<MedicineSeen>()
        .register_outgoing::<MonsterCaptured>()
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
    fn every_message_has_the_layout_of_the_client() {
        let found = ItemNews::Found { player: "Ann".into(), region: 25000, item: 0x0102 };
        assert_eq!(bytes(&found), [0, 3, 0, b'A', b'n', b'n', 0xa8, 0x61, 2, 1, 0, 0]);
        let unpacked = ItemNews::Unpacked { kind: 3, player: "Ann".into(), item: 7 };
        assert_eq!(bytes(&unpacked), [1, 3, 3, 0, b'A', b'n', b'n', 7, 0, 0, 0]);
        assert_eq!(bytes(&MagicPopWin { item: 7, amount: 1 }), [7, 0, 0, 0, 1, 0]);
        let news = ReinforcementNews { player: "Ann".into(), item_code: "IT".into(), plus: 12 };
        assert_eq!(bytes(&news), [3, 0, b'A', b'n', b'n', 2, 0, b'I', b'T', 12, 0]);
        let news = LegendNews { player: "Ann".into(), item_code: "IT".into() };
        assert_eq!(bytes(&news), [3, 0, b'A', b'n', b'n', 2, 0, b'I', b'T']);
        assert_eq!(bytes(&MedicineSeen { entity: 9, item: 7 }), [9, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(bytes(&MonsterCaptured { trap: 0, monster: 9 }), [0, 0, 0, 0, 9, 0, 0, 0]);
    }
}
