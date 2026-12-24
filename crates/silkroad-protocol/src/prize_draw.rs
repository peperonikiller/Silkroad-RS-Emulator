//! The prize draw ("Subscription Event") in iSRO 1.696. Every layout names the
//! client function that writes or reads it.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// Bit of the event mask in 3013. While it is set and the client has no offers,
/// a click on an NPC asks for them with 7679 (0087EF60).
pub const EVENT_FLAG: u32 = 0x40;

pub const ANY_RACE: u8 = 3;
pub const ANY_GENDER: u8 = 2;

/// Writer 0087EF60.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7679)]
pub struct PrizeTableRequest;

/// What one entry costs, or 0 and 0 for an unused place.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct PrizeCost {
    pub item: u32,
    pub amount: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum PrizeKind {
    /// The button says that the result is known at once (00E80720).
    #[silkroad(value = 1)]
    Instant,
    /// Winners are drawn later.
    #[silkroad(value = 2)]
    Later,
}

/// Reader 008FC8C0. The window reads the fields in 00E80D00.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct PrizeOffer {
    pub id: u32,
    pub kind: PrizeKind,
    pub min_level: u8,
    pub max_level: u8,
    /// 0 Chinese, 1 European, 3 any.
    pub race: u8,
    /// 0 female, 1 male, 2 any.
    pub gender: u8,
    /// Copied by the window and not shown. The meaning is unknown.
    pub unknown_1: u32,
    /// Never read by the window. The meaning is unknown.
    pub unknown_2: u32,
    pub unknown_3: u32,
    pub prize: u32,
    pub prize_amount: u32,
    pub costs: [PrizeCost; 3],
}

/// Reader 00D95E90. The client keeps the first offer that it gets for an ID.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb679)]
pub struct PrizeTable {
    #[silkroad(list_type = "break")]
    pub offers: Vec<PrizeOffer>,
}

/// Reader 00DFA5A0. Opens the window with these offers of the table.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x34fa)]
pub struct PrizeWindow {
    #[silkroad(list_type = "break")]
    pub offers: Vec<u32>,
}

/// Writer 00D3E950. The button of an offer calls it (00E801F0).
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x74f6)]
pub struct EnterPrizeDraw {
    pub offer: u32,
    /// The words on the button. They decide nothing.
    pub button: String,
}

/// Reader 00DFABC0. It shows one message box. 4, 5, 6 and 8 show the same text as 3.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb4f6)]
pub struct PrizeDrawReply {
    pub offer: u32,
    pub result: PrizeResult,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum PrizeResult {
    #[silkroad(value = 1)]
    Entered,
    #[silkroad(value = 2)]
    NoEntriesLeft,
    #[silkroad(value = 3)]
    NotAllowed,
    #[silkroad(value = 7)]
    BagFull,
    #[silkroad(value = 12)]
    Won,
    #[silkroad(value = 13)]
    Lost,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<PrizeTableRequest>()
        .register_incoming::<EnterPrizeDraw>()
        .register_outgoing::<PrizeTable>()
        .register_outgoing::<PrizeWindow>()
        .register_outgoing::<PrizeDrawReply>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use skrillax_packet::SerdeContext;
    use skrillax_serde::{Deserialize, Serialize};

    fn written(packet: impl Serialize) -> Vec<u8> {
        let mut out = BytesMut::new();
        packet.write_to(&mut out, &SerdeContext::default());
        out.to_vec()
    }

    #[test]
    fn an_offer_has_every_field_that_the_client_reads() {
        // 008FC8C0: u32, five u8, eleven u32. 00D95E90: 1 before each, 2 at the end.
        let offer = PrizeOffer {
            id: 9,
            kind: PrizeKind::Instant,
            min_level: 10,
            max_level: 100,
            race: ANY_RACE,
            gender: ANY_GENDER,
            unknown_1: 0,
            unknown_2: 0,
            unknown_3: 0,
            prize: 61,
            prize_amount: 5,
            costs: [PrizeCost { item: 4, amount: 3 }, PrizeCost::default(), PrizeCost::default()],
        };
        let bytes = written(PrizeTable { offers: vec![offer] });
        let mut expected = vec![1, 9, 0, 0, 0, 1, 10, 100, 3, 2];
        for value in [0u32, 0, 0, 61, 5, 4, 3, 0, 0, 0, 0] {
            expected.extend(value.to_le_bytes());
        }
        expected.push(2);
        assert_eq!(bytes, expected);
        assert_eq!(written(PrizeTable { offers: vec![] }), [2]);
        assert!(PrizeTableRequest::read_from(&mut &[][..], &SerdeContext::default()).is_ok());
    }

    #[test]
    fn the_window_the_entry_and_the_result_match_the_client() {
        // 00DFA5A0
        assert_eq!(written(PrizeWindow { offers: vec![9, 10] }), [1, 9, 0, 0, 0, 1, 10, 0, 0, 0, 2]);
        // 00D3E950 writes the ID and 00876020 a u16 length with the text.
        let entry = EnterPrizeDraw::read_from(&mut &[9, 0, 0, 0, 2, 0, b'G', b'o'][..], &SerdeContext::default()).unwrap();
        assert_eq!(entry, EnterPrizeDraw { offer: 9, button: "Go".into() });
        // 00DFABC0
        for (result, code) in [
            (PrizeResult::Entered, 1),
            (PrizeResult::NoEntriesLeft, 2),
            (PrizeResult::NotAllowed, 3),
            (PrizeResult::BagFull, 7),
            (PrizeResult::Won, 12),
            (PrizeResult::Lost, 13),
        ] {
            assert_eq!(written(PrizeDrawReply { offer: 9, result }), [9, 0, 0, 0, code]);
        }
    }
}
