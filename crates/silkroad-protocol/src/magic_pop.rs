use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};

/// C->S: 0x7119 - Magic Pop coupon exchange at the selected NPC
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq, Deserialize, Serialize, ByteSize)]
#[packet(opcode = 0x7119)]
pub struct MagicPopOpenRequest {
    pub npc_unique_id: u32,
}

/// S->C: 0xB119 - Magic Pop coupon exchange response
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq, Deserialize, Serialize, ByteSize)]
#[packet(opcode = 0xB119)]
pub struct MagicPopOpenResponse {
    pub result: u8,
    pub code: u16,
}

impl MagicPopOpenResponse {
    pub fn success() -> Self {
        Self { result: 1, code: 0 }
    }

    pub fn failure(code: u16) -> Self {
        Self { result: 2, code }
    }
}

/// C->S: 0x7118 - Magic Pop Card Play request
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq, Serialize, ByteSize)]
#[packet(opcode = 0x7118)]
pub struct MagicPopPlayRequest {
    pub npc_unique_id: u32,
    /// GachaItemSet selection number, not the inventory item reference.
    pub selection_id: u32,
    pub card_slot: u8,
    pub card_kind: u8,
}

// 1.696 B2AF24 writes the selected world entity, selection number, absolute slot and
// card tier. The earlier screen at A97013 only writes the normal-card prefix.
impl Deserialize for MagicPopPlayRequest {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let npc_unique_id = u32::read_from(reader, ctx)?;
        let selection_id = u32::read_from(reader, ctx)?;
        let card_slot = u8::read_from(reader, ctx)?;
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail)?;
        let card_kind = match tail.as_slice() {
            [] => 0,
            [tier] => *tier,
            _ => 255, // rejected by the agent
        };
        Ok(Self {
            npc_unique_id,
            selection_id,
            card_slot,
            card_kind,
        })
    }
}

/// S->C: 0xB118 - Magic Pop Card Play response
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq, Deserialize, Serialize, ByteSize)]
#[packet(opcode = 0xB118)]
pub enum MagicPopPlayResponse {
    #[silkroad(value = 1)]
    Success {
        win_result: u8, // 1 = Win, 2 = Lose
    },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_serde::SerdeContext;
    use std::io::Cursor;

    #[test]
    fn magic_pop_open_request_roundtrip() {
        let req = MagicPopOpenRequest { npc_unique_id: 12345 };
        let mut buf = bytes::BytesMut::new();
        req.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(buf.len(), 4);
        let mut cursor = Cursor::new(&buf[..]);
        let decoded = MagicPopOpenRequest::read_from(&mut cursor, &SerdeContext::default()).unwrap();
        assert_eq!(decoded.npc_unique_id, 12345);
    }

    #[test]
    fn magic_pop_open_response_roundtrip() {
        let resp = MagicPopOpenResponse::success();
        let mut buf = bytes::BytesMut::new();
        resp.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(buf.len(), 3);
        let mut cursor = Cursor::new(&buf[..]);
        let decoded = MagicPopOpenResponse::read_from(&mut cursor, &SerdeContext::default()).unwrap();
        assert_eq!(decoded, resp);
    }

    #[test]
    fn normal_play_from_the_second_inventory_page() {
        let bytes = [138u8, 0, 0, 0, 0x07, 0x0f, 0, 0, 47, 0];
        let play = MagicPopPlayRequest::read_from(&mut Cursor::new(bytes), &SerdeContext::default()).unwrap();
        assert_eq!((play.npc_unique_id, play.selection_id, play.card_slot, play.card_kind), (138, 3847, 47, 0));
    }

    #[test]
    fn magic_pop_play_request_roundtrip() {
        let req = MagicPopPlayRequest {
            npc_unique_id: 1,
            card_kind: 1,
            selection_id: 3918,
            card_slot: 17,
        };
        let mut buf = bytes::BytesMut::new();
        req.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(buf.len(), 10);
        let normal = MagicPopPlayRequest::read_from(&mut Cursor::new(&buf[..9]), &SerdeContext::default()).unwrap();
        assert_eq!(normal.card_kind, 0);
        assert_eq!(normal.card_slot, 17);
        let mut cursor = Cursor::new(&buf[..]);
        let decoded = MagicPopPlayRequest::read_from(&mut cursor, &SerdeContext::default()).unwrap();
        assert_eq!(decoded, req);
    }

    #[test]
    fn magic_pop_play_response_roundtrip() {
        let resp_win = MagicPopPlayResponse::Success { win_result: 1 };
        let mut buf = bytes::BytesMut::new();
        resp_win.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(buf.len(), 2);
        let mut cursor = Cursor::new(&buf[..]);
        let decoded = MagicPopPlayResponse::read_from(&mut cursor, &SerdeContext::default()).unwrap();
        assert_eq!(decoded, resp_win);

        let resp_lose = MagicPopPlayResponse::Success { win_result: 2 };
        let mut buf = bytes::BytesMut::new();
        resp_lose.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(buf.len(), 2);
        let mut cursor = Cursor::new(&buf[..]);
        let decoded = MagicPopPlayResponse::read_from(&mut cursor, &SerdeContext::default()).unwrap();
        assert_eq!(decoded, resp_lose);
    }
}
