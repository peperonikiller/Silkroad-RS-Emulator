use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// C->S: 0x7119 - Magic Pop / Gacha window open notification from client
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq, Deserialize, Serialize, ByteSize)]
#[packet(opcode = 0x7119)]
pub struct MagicPopOpenRequest {
    pub npc_unique_id: u32,
}

/// S->C: 0xB119 - Magic Pop / Gacha window open response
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
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq, Deserialize, Serialize, ByteSize)]
#[packet(opcode = 0x7118)]
pub struct MagicPopPlayRequest {
    pub item_set_id: u32,
    pub target_item_ref_id: u32,
    pub card_slot: u8,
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
    Failure {
        error_code: u16,
    },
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
    fn magic_pop_play_request_roundtrip() {
        let req = MagicPopPlayRequest {
            item_set_id: 1,
            target_item_ref_id: 25833,
            card_slot: 17,
        };
        let mut buf = bytes::BytesMut::new();
        req.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(buf.len(), 9);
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
