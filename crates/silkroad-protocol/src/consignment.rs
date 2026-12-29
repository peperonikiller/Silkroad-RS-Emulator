//! Consignment market of the official 1.696 client. The list of a seller
//! (750E and B50E) lives in `inventory`. See docs/systems/consignment.md for
//! the client address behind every layout.
use crate::typed_text::TypedText;
use crate::inventory::ItemInfo;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// Rows on one page of the search window.
pub const PAGE_ROWS: usize = 10;

/// NPC menu bit and option of "Access consignment/purchases/settlements."
/// 00D1AD85 turns the bit into menu entry 0x3F, 00D2E8BF sends 7046 with this
/// option, and B046 with the same option opens the market window (00DBF4F8).
pub const NPC_MENU_BIT_MARKET: u8 = 0x21;

/// Values of the state byte in every listing row.
pub mod state {
    pub const SELLING: u8 = 0;
    pub const SOLD: u8 = 1;
    pub const EXPIRED: u8 = 2;
}

/// Codes of error category 0x20.
pub mod error {
    pub const DEPOSIT_TOO_SMALL: u16 = 0x7008;
    pub const NOT_FOR_SALE: u16 = 0x700A;
    pub const NOT_ENOUGH_GOLD: u16 = 0x700D;
    pub const INVENTORY_FULL: u16 = 0x700E;
    pub const NO_LONGER_FOR_SALE: u16 = 0x7019;
    pub const INVALID_SEARCH: u16 = 0x701B;
    pub const PRICE_OUT_OF_RANGE: u16 = 0x701C;
    pub const ALREADY_SETTLED: u16 = 0x701E;
    pub const CANNOT_CANCEL: u16 = 0x701F;
    pub const TEXT_TOO_SHORT: u16 = 0x7021;
}

/// 00F25BC0 sends 1 for an own registration, 00F25DA0 sends 0 for a search row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7506)]
pub struct ConsignmentDetails {
    pub view: u8,
    pub seller: String,
    pub listing: u32,
    pub reference: u32,
}

/// 00D452B0. Sent when the market window closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7507)]
pub struct ConsignmentClose;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentOffer {
    pub bag_slot: u8,
    pub amount: u32,
    pub reference: u32,
    pub category: u32,
    pub price: u64,
}

/// 00F103F0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7508)]
pub struct ConsignmentRegister {
    pub offers: Vec<ConsignmentOffer>,
}

/// 00F10160.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7509)]
pub enum ConsignmentCancel {
    #[silkroad(value = 0)]
    All,
    #[silkroad(value = 1)]
    One { listing: u32 },
}

/// 00D451A0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x750A)]
pub struct ConsignmentBuy {
    pub seller: String,
    pub listing: u32,
    pub reference: u32,
}

/// 00F07FF0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x750B)]
pub struct ConsignmentSettle {
    pub listings: Vec<u32>,
}

/// 00D45C80. Mode 2 turns the page of the search before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x750C)]
pub struct ConsignmentSearch {
    pub mode: u8,
    pub page: u8,
    pub category: u32,
    pub degree: u8,
    pub text: String,
}
crate::typed_text::read_typed!(ConsignmentSearch { mode: u8, page: u8, category: u32, degree: u8, text: TypedText });

/// 00D45690. The client turns item names into reference IDs by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x750D)]
pub struct ConsignmentNameSearch {
    pub mode: u8,
    pub page: u8,
    #[silkroad(when = "mode != 2")]
    pub terms: Option<ConsignmentNames>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentNames {
    pub references: Vec<u32>,
    pub text: TypedText,
}

/// 00E02CA0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB506)]
pub enum ConsignmentDetailsResponse {
    #[silkroad(value = 1)]
    Success { view: u8, seller: String, listing: u32, item: ItemInfo },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00E02C40.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB507)]
pub enum ConsignmentCloseResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentRegistered {
    pub bag_slot: u8,
    pub state: u8,
    pub listing: u32,
    pub reference: u32,
    pub deposit: u64,
    pub fee: u64,
    /// Seconds since 1970, like every time in this protocol.
    pub ends_at: i64,
}

/// 00E03F30. Rows follow the order of the request. The client takes price and
/// amount from its own waiting rows and clears the bag slots itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB508)]
pub enum ConsignmentRegisterResponse {
    #[silkroad(value = 1)]
    Success { rows: Vec<ConsignmentRegistered> },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentReturned {
    pub listing: u32,
    pub bag_slot: u8,
    pub item: ItemInfo,
}

/// 00E042B0. The client puts the items into the bag itself.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB509)]
pub enum ConsignmentCancelResponse {
    #[silkroad(value = 1)]
    Success { rows: Vec<ConsignmentReturned> },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00E02A40, used by 00F1C160. The client puts the item into the bag itself.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB50A)]
pub enum ConsignmentBuyResponse {
    #[silkroad(value = 1)]
    Success { listing: u32, bag_slot: u8, item: ItemInfo },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00E04460.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB50B)]
pub enum ConsignmentSettleResponse {
    #[silkroad(value = 1)]
    Success { listings: Vec<u32> },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00F1D3C0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentRow {
    pub listing: u32,
    pub seller: String,
    pub state: u8,
    pub reference: u32,
    pub amount: u32,
    pub price: u64,
    pub ends_at: i64,
}

/// B50C and B50D share the reader 00E04570. It reads no rows when the page
/// count is zero.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentPage {
    count: u8,
    pages: u8,
    #[silkroad(list_type = "calculated", calculate = "count")]
    rows: Vec<ConsignmentRow>,
}

impl ConsignmentPage {
    /// Drops everything that the client could not show.
    pub fn new(pages: u8, mut rows: Vec<ConsignmentRow>) -> Self {
        rows.truncate(if pages == 0 { 0 } else { PAGE_ROWS });
        let count = rows.len() as u8;
        Self { count, pages: if count == 0 { 0 } else { pages }, rows }
    }

    pub fn rows(&self) -> &[ConsignmentRow] {
        &self.rows
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB50C)]
pub enum ConsignmentSearchResponse {
    #[silkroad(value = 1)]
    Success { page: ConsignmentPage },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB50D)]
pub enum ConsignmentNameSearchResponse {
    #[silkroad(value = 1)]
    Success { page: ConsignmentPage },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ConsignmentNotice {
    pub listing: u32,
    pub reference: u32,
    pub state: u8,
    pub ends_at: i64,
}

/// 00E038B0. Tells a seller about a sale (1) or an expired listing (2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x350D)]
pub struct ConsignmentNotices {
    pub rows: Vec<ConsignmentNotice>,
}

/// 00E02D80. Percentages by price: below 1, 10, 100 and 1,000 million, below 10
/// billion, and from there on. The register page multiplies each price with
/// `deposit` (00F12560). Nothing in the client uses the second row, so `fee`
/// is an inference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x350E)]
pub struct ConsignmentRates {
    pub deposit: [u32; 6],
    pub fee: [u32; 6],
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<ConsignmentDetails>()
        .register_incoming::<ConsignmentClose>()
        .register_incoming::<ConsignmentRegister>()
        .register_incoming::<ConsignmentCancel>()
        .register_incoming::<ConsignmentBuy>()
        .register_incoming::<ConsignmentSettle>()
        .register_incoming::<ConsignmentSearch>()
        .register_incoming::<ConsignmentNameSearch>()
        .register_outgoing::<ConsignmentDetailsResponse>()
        .register_outgoing::<ConsignmentCloseResponse>()
        .register_outgoing::<ConsignmentRegisterResponse>()
        .register_outgoing::<ConsignmentCancelResponse>()
        .register_outgoing::<ConsignmentBuyResponse>()
        .register_outgoing::<ConsignmentSettleResponse>()
        .register_outgoing::<ConsignmentSearchResponse>()
        .register_outgoing::<ConsignmentNameSearchResponse>()
        .register_outgoing::<ConsignmentNotices>()
        .register_outgoing::<ConsignmentRates>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec_test::exact;
    use crate::inventory::{
        ConsignmentItem, ConsignmentResponse, ConsignmentResult, ExpendableItemContentData, ItemContentData, RentInfo,
    };

    const ID: u32 = 0x01020304;
    const END: i64 = 0x0102030405;
    const END_BYTES: [u8; 8] = [5, 4, 3, 2, 1, 0, 0, 0];
    const POTIONS: [u8; 10] = [0, 0, 0, 0, 4, 0, 0, 0, 18, 0];

    fn potions() -> ItemInfo {
        ItemInfo {
            rent: RentInfo::Empty,
            content: ItemContentData::new_expendable(4, ExpendableItemContentData::new(18)),
        }
    }

    #[test]
    fn requests_match_the_client_writers() {
        exact(
            0x7506,
            ConsignmentDetails { view: 1, seller: "ab".into(), listing: ID, reference: 4 },
            &[1, 2, 0, b'a', b'b', 4, 3, 2, 1, 4, 0, 0, 0],
        );
        exact(0x7507, ConsignmentClose, &[]);
        let offer = ConsignmentOffer { bag_slot: 17, amount: 18, reference: 4, category: 42, price: 7 };
        exact(
            0x7508,
            ConsignmentRegister { offers: vec![offer] },
            &[1, 17, 18, 0, 0, 0, 4, 0, 0, 0, 42, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0],
        );
        exact(0x7509, ConsignmentCancel::All, &[0]);
        exact(0x7509, ConsignmentCancel::One { listing: ID }, &[1, 4, 3, 2, 1]);
        exact(
            0x750A,
            ConsignmentBuy { seller: "a".into(), listing: ID, reference: 4 },
            &[1, 0, b'a', 4, 3, 2, 1, 4, 0, 0, 0],
        );
        exact(0x750B, ConsignmentSettle { listings: vec![ID] }, &[1, 4, 3, 2, 1]);
        exact(
            0x750C,
            ConsignmentSearch { mode: 1, page: 0, category: 42, degree: 21, text: "a".into() },
            &[1, 0, 42, 0, 0, 0, 21, 1, 0, b'a'],
        );
        exact(0x750D, ConsignmentNameSearch { mode: 2, page: 3, terms: None }, &[2, 3]);
        exact(
            0x750D,
            ConsignmentNameSearch {
                mode: 1,
                page: 0,
                terms: Some(ConsignmentNames { references: vec![4], text: "a".into() }),
            },
            &[1, 0, 1, 4, 0, 0, 0, 1, 0, b'a'],
        );
    }

    #[test]
    fn a_seller_list_has_a_64_bit_end_time() {
        // 00E0300D pushes 8 before it reads the last field of a row.
        let item = ConsignmentItem::new(ID, 1, 4, 18, 7, 2, 3, END);
        exact(
            0xB50E,
            ConsignmentResponse::new(ConsignmentResult::success(vec![item])),
            &[
                &[1, 1, 4, 3, 2, 1, 1, 4, 0, 0, 0, 18, 0, 0, 0][..],
                &[7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0],
                &END_BYTES,
            ]
            .concat(),
        );
    }

    #[test]
    fn replies_match_the_client_readers() {
        exact(
            0xB506,
            ConsignmentDetailsResponse::Success { view: 0, seller: "a".into(), listing: ID, item: potions() },
            &[&[1, 0, 1, 0, b'a', 4, 3, 2, 1][..], &POTIONS].concat(),
        );
        exact(0xB507, ConsignmentCloseResponse::Success, &[1]);
        let row = ConsignmentRegistered {
            bag_slot: 17,
            state: 0,
            listing: ID,
            reference: 4,
            deposit: 2,
            fee: 3,
            ends_at: END,
        };
        exact(
            0xB508,
            ConsignmentRegisterResponse::Success { rows: vec![row] },
            &[
                &[1, 1, 17, 0, 4, 3, 2, 1, 4, 0, 0, 0][..],
                &[2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0],
                &END_BYTES,
            ]
            .concat(),
        );
        exact(
            0xB509,
            ConsignmentCancelResponse::Success {
                rows: vec![ConsignmentReturned { listing: ID, bag_slot: 18, item: potions() }],
            },
            &[&[1, 1, 4, 3, 2, 1, 18][..], &POTIONS].concat(),
        );
        exact(
            0xB50A,
            ConsignmentBuyResponse::Success { listing: ID, bag_slot: 18, item: potions() },
            &[&[1, 4, 3, 2, 1, 18][..], &POTIONS].concat(),
        );
        exact(0xB50A, ConsignmentBuyResponse::Failure { code: error::NO_LONGER_FOR_SALE }, &[2, 0x19, 0x70]);
        exact(0xB50B, ConsignmentSettleResponse::Success { listings: vec![ID] }, &[1, 1, 4, 3, 2, 1]);
        let notice = ConsignmentNotice { listing: ID, reference: 4, state: 1, ends_at: END };
        exact(
            0x350D,
            ConsignmentNotices { rows: vec![notice] },
            &[&[1, 4, 3, 2, 1, 4, 0, 0, 0, 1][..], &END_BYTES].concat(),
        );
    }

    #[test]
    fn the_rates_are_two_rows_of_six() {
        let bytes: Vec<u8> = (1..=12).flat_map(|rate: u32| rate.to_le_bytes()).collect();
        exact(0x350E, ConsignmentRates { deposit: [1, 2, 3, 4, 5, 6], fee: [7, 8, 9, 10, 11, 12] }, &bytes);
    }

    #[test]
    fn both_searches_share_one_page_layout() {
        let row = ConsignmentRow {
            listing: ID,
            seller: "a".into(),
            state: 0,
            reference: 4,
            amount: 18,
            price: 7,
            ends_at: END,
        };
        let page = ConsignmentPage::new(2, vec![row.clone()]);
        let bytes = [
            &[1, 1, 2, 4, 3, 2, 1, 1, 0, b'a', 0, 4, 0, 0, 0, 18, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0][..],
            &END_BYTES,
        ]
        .concat();
        exact(0xB50C, ConsignmentSearchResponse::Success { page: page.clone() }, &bytes);
        exact(0xB50D, ConsignmentNameSearchResponse::Success { page }, &bytes);
        let empty = ConsignmentPage::new(0, vec![row.clone()]);
        exact(0xB50C, ConsignmentSearchResponse::Success { page: empty }, &[1, 0, 0]);
        assert_eq!(ConsignmentPage::new(1, vec![row; 11]).rows().len(), PAGE_ROWS);
    }
}
