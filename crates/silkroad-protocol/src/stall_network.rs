//! Search over all open stalls of the official 1.696 client. See
//! docs/systems/stalls.md. Errors use the codes of the stall.
use crate::inventory::{ItemContentData, RentInfo};
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};

/// The client numbers its rows with page times 15 (00CB2EC0) and shows 15.
pub const ROWS_PER_PAGE: usize = 15;

/// The search code of the stall network (00CD73A9): only in town.
pub const NOT_IN_TOWN: u16 = 0x3C58;

/// 00D48AC0, called from 00CB5D90.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7461)]
pub struct StallNetworkSearch {
    /// 1 for the first search, 2 for a later one, 3 for another page.
    pub kind: u8,
    /// Counted from zero.
    pub page: u8,
    /// The same table as the consignment search.
    pub category: u32,
    /// Zero for any degree.
    pub degree: u8,
}

/// 00D48BA0. The window was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7462)]
pub struct StallNetworkClose;

/// 00D48990. Every field comes back from the row unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7463)]
pub struct StallNetworkBuy {
    pub owner: u32,
    pub slot: u8,
    pub price: u64,
    pub amount: u16,
    pub level: u8,
    pub offer: u64,
}

/// 00CB2EC0. The client shows neither `owner`, `slot` nor `offer`. It copies
/// and compares them, so they are free for the server.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct StallNetworkRow {
    pub rent: RentInfo,
    pub content: ItemContentData,
    pub owner: u32,
    pub seller: String,
    pub slot: u8,
    pub amount: u16,
    pub level: u8,
    pub price: u64,
    pub offer: u64,
}

/// The number of rows comes before the number of pages, and the rows follow.
#[derive(Clone, Debug, Default)]
pub struct StallNetworkPage {
    /// The client reads nothing more when this is zero.
    pub pages: u8,
    pub rows: Vec<StallNetworkRow>,
}

impl StallNetworkPage {
    fn count(&self) -> Result<u8, SerializationError> {
        if self.rows.len() > ROWS_PER_PAGE || (self.pages == 0 && !self.rows.is_empty()) {
            return Err(too_many(self.rows.len()));
        }
        Ok(self.rows.len() as u8)
    }
}

fn too_many(actual: usize) -> SerializationError {
    SerializationError::LengthOutOfRange {
        field: "stall network rows",
        actual,
        maximum: ROWS_PER_PAGE as u64,
        width: 1,
    }
}

impl ByteSize for StallNetworkPage {
    fn byte_size(&self) -> usize {
        2 + self.rows.iter().map(ByteSize::byte_size).sum::<usize>()
    }
}

impl Serialize for StallNetworkPage {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.count()?.write_to(writer, ctx)?;
        self.pages.write_to(writer, ctx)?;
        self.rows.iter().try_for_each(|row| row.write_to(writer, ctx))
    }
}

impl Deserialize for StallNetworkPage {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let count = usize::from(u8::read_from(reader, ctx)?);
        let pages = u8::read_from(reader, ctx)?;
        if count > ROWS_PER_PAGE {
            return Err(too_many(count));
        }
        let count = if pages == 0 { 0 } else { count };
        let rows = (0..count).map(|_| StallNetworkRow::read_from(reader, ctx)).collect::<Result<_, _>>()?;
        Ok(Self { pages, rows })
    }
}

/// 00DEB330.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB461)]
pub enum StallNetworkSearchResponse {
    #[silkroad(value = 1)]
    Success { page: StallNetworkPage },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00DEB5F0. The client reads the byte and does not use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB462)]
pub struct StallNetworkCloseResponse {
    pub result: u8,
}

/// 00DEB240. After a success the client puts the item of the row into its
/// first free bag slot on its own (00CB0FC0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB463)]
pub enum StallNetworkBuyResponse {
    #[silkroad(value = 1)]
    Success,
    /// Codes 1 to 5 use error category 0x1A, all others category 10.
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

pub(crate) fn register(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<StallNetworkSearch>()
        .register_incoming::<StallNetworkClose>()
        .register_incoming::<StallNetworkBuy>()
        .register_outgoing::<StallNetworkSearchResponse>()
        .register_outgoing::<StallNetworkCloseResponse>()
        .register_outgoing::<StallNetworkBuyResponse>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec_test::exact;
    use crate::inventory::ExpendableItemContentData;

    fn row() -> StallNetworkRow {
        StallNetworkRow {
            rent: RentInfo::Empty,
            content: ItemContentData::new_expendable(4, ExpendableItemContentData::new(18)),
            owner: 0x01020304,
            seller: "ab".into(),
            slot: 3,
            amount: 18,
            level: 20,
            price: 0x0102,
            offer: 0x0A0B,
        }
    }

    const ROW: [u8; 38] = [
        0, 0, 0, 0, 4, 0, 0, 0, 18, 0, // item
        4, 3, 2, 1, 2, 0, b'a', b'b', 3, 18, 0, 20, // owner, seller, place, quantity, level
        2, 1, 0, 0, 0, 0, 0, 0, 0x0B, 0x0A, 0, 0, 0, 0, 0, 0,
    ];

    #[test]
    fn requests_match_the_client_writers() {
        exact(
            0x7461,
            StallNetworkSearch { kind: 1, page: 2, category: 42, degree: 3 },
            &[1, 2, 42, 0, 0, 0, 3],
        );
        exact(0x7462, StallNetworkClose, &[]);
        exact(
            0x7463,
            StallNetworkBuy { owner: 0x01020304, slot: 3, price: 0x0102, amount: 18, level: 20, offer: 0x0A0B },
            &[4, 3, 2, 1, 3, 2, 1, 0, 0, 0, 0, 0, 0, 18, 0, 20, 0x0B, 0x0A, 0, 0, 0, 0, 0, 0],
        );
    }

    #[test]
    fn replies_match_the_client_readers() {
        let found = |pages, rows| StallNetworkSearchResponse::Success { page: StallNetworkPage { pages, rows } };
        exact(0xB461, found(0, vec![]), &[1, 0, 0]);
        exact(0xB461, found(2, vec![row()]), &[&[1, 1, 2][..], &ROW].concat());
        exact(0xB461, StallNetworkSearchResponse::Failure { code: NOT_IN_TOWN }, &[2, 0x58, 0x3C]);
        exact(0xB462, StallNetworkCloseResponse { result: 1 }, &[1]);
        exact(0xB463, StallNetworkBuyResponse::Success, &[1]);
        exact(0xB463, StallNetworkBuyResponse::Failure { code: 0x3C11 }, &[2, 0x11, 0x3C]);
    }

    #[test]
    fn a_page_never_holds_more_than_the_window() {
        let ctx = SerdeContext::default();
        let page = StallNetworkPage { pages: 1, rows: vec![row(); ROWS_PER_PAGE + 1] };
        assert!(page.write_to(&mut bytes::BytesMut::new(), &ctx).is_err());
        assert!(StallNetworkPage::read_from(&mut &[16u8, 1][..], &ctx).is_err());
    }
}
