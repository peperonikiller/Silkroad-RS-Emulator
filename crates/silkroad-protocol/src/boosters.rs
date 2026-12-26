//! Icons of the timed experience scrolls in iSRO 1.696. All times are seconds: the board
//! multiplies them by 1000 and compares them with the full time in the item data (00B836B0).
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Reader 00DCCF90. The first byte names the kind of icon, here a booster with the item type
/// 3-3-13-21. Other kinds have other fields.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3206)]
pub struct BoosterIcon {
    pub kind: u8,
    pub item: u32,
    /// 0 removes the icon.
    pub seconds: u32,
}

impl BoosterIcon {
    pub fn new(item: u32, seconds: u32) -> Self {
        Self { kind: 0x0F, item, seconds }
    }
}

/// Reader 00E04B30, for items with the type 3-3-3-10. The icon shows only when the fourth
/// parameter of the item is 1.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x325F)]
pub struct ItemEffectStarted {
    /// The client reads this number and does not use it.
    pub job: u32,
    pub item: u32,
    /// The second parameter of the item, four letters.
    pub effect: u32,
    pub value: u32,
    pub seconds: u32,
}

/// Reader 00E04C40.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3261)]
pub struct ItemEffectEnded {
    /// The client reads this number and does not use it.
    pub job: u32,
    pub item: u32,
    pub effect: u32,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_outgoing::<BoosterIcon>()
        .register_outgoing::<ItemEffectStarted>()
        .register_outgoing::<ItemEffectEnded>()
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
    fn icons_have_the_layout_that_the_client_reads() {
        assert_eq!(bytes(&BoosterIcon::new(33967, 3600)), [0x0F, 0xAF, 0x84, 0, 0, 0x10, 0x0E, 0, 0]);
        let effect = u32::from_be_bytes(*b"peru");
        assert_eq!(effect, 0x7065_7275, "compared at 00E04CAC");
        let started = ItemEffectStarted { job: 0, item: 24288, effect, value: 100, seconds: 3600 };
        assert_eq!(
            bytes(&started),
            [0, 0, 0, 0, 0xE0, 0x5E, 0, 0, b'u', b'r', b'e', b'p', 100, 0, 0, 0, 0x10, 0x0E, 0, 0]
        );
        let ended = ItemEffectEnded { job: 0, item: 24288, effect };
        assert_eq!(bytes(&ended), [0, 0, 0, 0, 0xE0, 0x5E, 0, 0, b'u', b'r', b'e', b'p']);
    }
}
