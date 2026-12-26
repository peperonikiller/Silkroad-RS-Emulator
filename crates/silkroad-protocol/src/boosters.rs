//! Icons of the timed experience scrolls in iSRO 1.696. All times are seconds: the board
//! multiplies them by 1000 and compares them with the full time in the item data (00B836B0).
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Reader 00DCCF90. The first byte names the kind of icon, here a booster with the item type
/// 3-3-13-21. Other kinds have other fields.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3206)]
pub enum BoosterIcon {
    // 00DCCFD6 reads a reference, the remaining contract seconds, then two
    // 16-bit combat timers. 00B837FD converts each to milliseconds.
    #[silkroad(value = 3)]
    Time { item: u32, seconds: u32, today: u16, carried: u16 },
    #[silkroad(value = 9)]
    SkillTime { item: u32, seconds: u32, today: u16, carried: u16 },
    #[silkroad(value = 15)]
    Scroll { item: u32, seconds: u32 },
}

impl BoosterIcon {
    pub fn new(item: u32, seconds: u32) -> Self {
        Self::Scroll { item, seconds }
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

/// Reader 00DF9C00. A package that runs, with an item that it lets the player use without
/// having it in the bag. The client shows the icon of the package with the time. It does not
/// overwrite an entry, so take the old one away first.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3159)]
pub struct LentItem {
    pub package: u32,
    pub seconds: u32,
    pub item: u32,
    pub uses: u8,
}

/// Reader 00DF9CE0. Takes the entry and the icon away. An unknown entry does nothing.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x315B)]
pub struct LentItemEnded {
    pub package: u32,
    pub item: u32,
}

/// Sender 00D3D590. Reverse scrolls add more, a berserk potion does not.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x715F)]
pub struct UseLentItem {
    pub package: u32,
    pub item: u32,
}

/// Reader 00DF9E80. A success takes one use off and starts the reuse time of the item.
/// The code of a failure is shown like the one of B04C.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xB15F)]
pub enum UseLentItemResponse {
    #[silkroad(value = 1)]
    Success { package: u32, item: u32 },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_outgoing::<BoosterIcon>()
        .register_outgoing::<ItemEffectStarted>()
        .register_outgoing::<ItemEffectEnded>()
        .register_outgoing::<LentItem>()
        .register_outgoing::<LentItemEnded>()
        .register_incoming::<UseLentItem>()
        .register_outgoing::<UseLentItemResponse>()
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
        assert_eq!(bytes(&BoosterIcon::Time { item:1, seconds:2, today:3, carried:4 }), [3,1,0,0,0,2,0,0,0,3,0,4,0]);
        assert_eq!(bytes(&BoosterIcon::SkillTime { item:1, seconds:2, today:3, carried:4 })[0], 9);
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

    #[test]
    fn a_lent_item_has_the_layout_that_the_client_reads() {
        let (package, item) = (23448, 23441);
        let ids = [0x98, 0x5B, 0, 0, 0x91, 0x5B, 0, 0];
        assert_eq!(
            bytes(&LentItem { package, seconds: 3600, item, uses: 1 }),
            [0x98, 0x5B, 0, 0, 0x10, 0x0E, 0, 0, 0x91, 0x5B, 0, 0, 1]
        );
        assert_eq!(bytes(&LentItemEnded { package, item }), ids);
        assert_eq!(bytes(&UseLentItem { package, item }), ids);
        assert_eq!(bytes(&UseLentItemResponse::Success { package, item }), [&[1][..], &ids].concat());
        assert_eq!(bytes(&UseLentItemResponse::Failure { error_code: 0x181E }), [2, 0x1E, 0x18]);
    }
}
