//! Coupon exchange in iSRO 1.696 (window 0x10A, `NIFItemTranslationWnd`) and the
//! exchange of equipment for another kind (window 0x109, `NIFEquipTranslationWnd`).
use skrillax_packet::Packet;
use skrillax_serde::*;

/// NPC menu bit that shows "Exchange items." (00D1B782 adds entry 0x50 for it).
/// The client opens the window by itself (00EC5930). No request announces it.
pub const NPC_MENU_BIT_ITEM_EXCHANGE: u8 = 0x29;

/// NPC menu bit that shows `UIIT_STT_CHARGE_GOLD_APPRAISAL_GEMSTONE` (00D1B5A5).
/// The client opens the window by itself (00E7C640).
pub const NPC_MENU_BIT_EQUIPMENT_EXCHANGE: u8 = 0x33;

/// Writer 00E7C9BE.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x758b)]
pub struct EquipmentExchangeRequest {
    pub npc: u32,
    pub slot: u8,
    pub wanted: u32,
}

/// Reader 00E7D060. Either reply empties the window. The item and the gold need
/// messages of their own.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb58b)]
pub enum EquipmentExchangeReply {
    /// The client reads the byte and does not use it.
    #[silkroad(value = 1)]
    Success { slot: u8 },
    /// The texts are those of B034 (008698B0).
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00EC5BB0. The wanted item is only there when the player can choose.
#[derive(Clone, Copy, Debug, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7591)]
pub struct ItemExchangeRequest {
    /// `refgift_exchangecoupon.txt` column 1.
    pub group: u32,
    pub slot: u8,
    pub wanted: Option<u32>,
}

impl ByteSize for ItemExchangeRequest {
    fn byte_size(&self) -> usize {
        5 + self.wanted.map_or(0, |_| 4)
    }
}

impl Serialize for ItemExchangeRequest {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.group.write_to(writer, ctx)?;
        self.slot.write_to(writer, ctx)?;
        match self.wanted {
            Some(item) => item.write_to(writer, ctx),
            None => Ok(()),
        }
    }
}

impl Deserialize for ItemExchangeRequest {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let group = u32::read_from(reader, ctx)?;
        let slot = u8::read_from(reader, ctx)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        // A cut or longer tail names no item, so a choice with it is refused.
        let wanted = <[u8; 4]>::try_from(rest).ok().map(u32::from_le_bytes);
        Ok(Self { group, slot, wanted })
    }
}

/// Reader 00EC4740. The reply only changes the coupon. The new item needs B034.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb591)]
pub enum ItemExchangeReply {
    #[silkroad(value = 1)]
    Success {
        slot: u8,
        /// Coupons left in the slot. 0 empties it.
        remaining: u16,
    },
    /// The client takes any value but 1. The texts are those of B034 (00CD6ED0).
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<ItemExchangeRequest>()
        .register_outgoing::<ItemExchangeReply>()
        .register_incoming::<EquipmentExchangeRequest>()
        .register_outgoing::<EquipmentExchangeReply>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(packet: &impl Serialize) -> Vec<u8> {
        let mut out = bytes::BytesMut::new();
        packet.write_to(&mut out, &SerdeContext::default()).unwrap();
        out.to_vec()
    }

    fn read(mut raw: &[u8]) -> Result<ItemExchangeRequest, SerializationError> {
        ItemExchangeRequest::read_from(&mut raw, &SerdeContext::default())
    }

    /// 00EC5BB0 writes the item only in mode 3.
    #[test]
    fn requests_with_and_without_a_choice() {
        let random = ItemExchangeRequest { group: 9, slot: 0x15, wanted: None };
        let chosen = ItemExchangeRequest { group: 24, slot: 0x15, wanted: Some(35364) };
        assert_eq!(bytes(&random), [9, 0, 0, 0, 0x15]);
        assert_eq!(bytes(&chosen), [24, 0, 0, 0, 0x15, 0x24, 0x8a, 0, 0]);
        assert_eq!(read(&bytes(&random)).unwrap(), random);
        assert_eq!(read(&bytes(&chosen)).unwrap(), chosen);
        assert_eq!((random.byte_size(), chosen.byte_size()), (5, 9));
        assert_eq!(read(&[24, 0, 0, 0, 0x15, 1, 2]).unwrap().wanted, None);
        assert!(read(&[24, 0, 0, 0]).is_err());
    }

    /// 00E7C9BE writes u32, u8, u32. 00E7D060 reads u8 1 and u8, or another u8 and u16.
    #[test]
    fn another_kind_of_equipment() {
        let request = EquipmentExchangeRequest { npc: 0x01020304, slot: 0x12, wanted: 228 };
        let raw = [4, 3, 2, 1, 0x12, 228, 0, 0, 0];
        assert_eq!(bytes(&request), raw);
        assert_eq!(EquipmentExchangeRequest::read_from(&mut &raw[..], &SerdeContext::default()).unwrap(), request);
        assert_eq!(bytes(&EquipmentExchangeReply::Success { slot: 0x12 }), [1, 0x12]);
        assert_eq!(bytes(&EquipmentExchangeReply::Failure { error: 0x180f }), [2, 0x0f, 0x18]);
    }

    /// 00EC4740 reads u8 1, u8 slot, u16 count, or another u8 and u16 error.
    #[test]
    fn replies() {
        assert_eq!(bytes(&ItemExchangeReply::Success { slot: 0x15, remaining: 0x102 }), [1, 0x15, 2, 1]);
        assert_eq!(bytes(&ItemExchangeReply::Failure { error: 0x1807 }), [2, 7, 0x18]);
    }
}
