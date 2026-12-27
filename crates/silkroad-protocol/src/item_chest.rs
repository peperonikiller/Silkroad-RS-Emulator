use crate::inventory::ItemInfo;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};
use skrillax_stream::registry::PacketRegistryBuilder;

/// Error code handled specially by `sro_client.exe` (`0x00DE5F92`) to clear the HUD Item Chest UI
/// when no items remain.
pub const ITEM_CHEST_ERROR_EMPTY: u16 = 0x9405;
/// Inventory full / cannot receive item error code (`0xB558` failure).
pub const ITEM_CHEST_ERROR_INVENTORY_FULL: u16 = 0x9404;
/// Generic failure / item already claimed or not found (`0xB558` failure).
pub const ITEM_CHEST_ERROR_UNAVAILABLE: u16 = 0x9402;

/// Source category constants verified in `sro_client.exe` v1.696 (`0x00E996DC..0x00E9984E`,
/// `0x00E9EC57..0x00E9EDB0`):
/// - `1`: Web Mall (`UIIT_STT_BOX_WEBMALL_TOOLTIP`)
/// - `2`: Web Gacha (`UIIT_STT_BOX_WEBGACHA_TOOLTIP`)
/// - `3`: Event (`UIIT_STT_SILKMALL_EVENT`)
pub const ITEM_CHEST_SOURCE_WEB_MALL: u32 = 1;
pub const ITEM_CHEST_SOURCE_WEB_GACHA: u32 = 2;
pub const ITEM_CHEST_SOURCE_EVENT: u32 = 3;

/// `S->C 0x3556`: Marks HUD Item Chest (`0xCE`) dirty and lights up the HUD Chest icon.
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DEBBA0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3556)]
pub struct ItemChestNotify;

/// `C->S 0x7557`: Requests a 1-based page of unclaimed items in the HUD Item Chest (20 per page).
/// Byte-verified against `sro_client.exe` v1.696 (`0x00D46290`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7557)]
pub struct ItemChestListRequest {
    pub page: u8,
}

/// Item identity + source category in `0xB557` / `0x355B`.
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE5E07..0x00DE5E74`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
#[silkroad(size = 4)]
pub enum ItemChestEntryItem {
    #[silkroad(value = 1)]
    WebMall {
        #[silkroad(size = 2)]
        name: String,
    },
    #[silkroad(value = 2)]
    WebGacha { item_ref_id: u32 },
    #[silkroad(value = 3)]
    Event { item_ref_id: u32 },
}

/// Single row in `0xB557` / `0x355B`.
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE5DF8..0x00DE5EC2`, `0x00E99490..0x00E99890`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ItemChestEntry {
    pub serial_id: u64,
    pub item: ItemChestEntryItem,
    pub amount: u32,
    /// Unix epoch seconds (`__time64_t`, passed to `_localtime64_s` by the client).
    pub timestamp: u64,
}

/// `S->C 0xB557`: Response to `ItemChestListRequest` (`0x7557`).
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE5C90`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB557)]
pub enum ItemChestListResponse {
    #[silkroad(value = 1)]
    Success {
        total_pages: u8,
        current_page: u8,
        entries: Vec<ItemChestEntry>,
    },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

/// `S->C 0x355B`: Server-pushed page update for HUD Item Chest (`0xCE`).
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE6440`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x355B)]
pub struct ItemChestPushUpdate {
    pub total_pages: u8,
    pub current_page: u8,
    pub entries: Vec<ItemChestEntry>,
}

/// `C->S 0x7558`: Take All sends a zero serial (1.696, 00E98C79).
/// Take sends the selected row's serial (00E98D3C). Both use 00D471E0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7558)]
pub struct ItemChestClaimRequest {
    pub serial_id: u64,
}

impl ItemChestClaimRequest {
    pub const TAKE_ALL: Self = Self { serial_id: 0 };
}

/// Inventory slot + item payload delivered in `0xB558`.
/// `slot` is the raw protocol inventory slot (`17 + bag_index`).
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct ItemChestClaimedSlot {
    pub slot: u8,
    pub item: ItemInfo,
}

/// `S->C 0xB558`: Response to `ItemChestClaimRequest` (`0x7558`).
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE6210`).
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB558)]
pub enum ItemChestClaimResponse {
    #[silkroad(value = 1)]
    Success {
        #[silkroad(size = 4)]
        items: Vec<ItemChestClaimedSlot>,
    },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

/// `C->S 0x7559`: Requests a 1-based page of the HUD Item Chest receive history log.
/// Byte-verified against `sro_client.exe` v1.696 (`0x00D42120`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7559)]
pub struct ItemChestHistoryRequest {
    pub page: u32,
}

/// Single row in `0xB559`.
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE506C..0x00DE50B0`, `0x00E9E930..0x00E9EDC0`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ItemChestHistoryEntry {
    #[silkroad(size = 2)]
    pub item_name: String,
    pub amount: u8,
    pub character_name: String,
    pub source_type: u32,
    /// Unix epoch seconds (`__time64_t`, passed to `_localtime64_s` by the client).
    pub timestamp: u64,
}

/// Wrapper for conditional entry list when `total_pages != 0` in `0xB559`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ItemChestHistoryPage {
    pub entries: Vec<ItemChestHistoryEntry>,
}

/// `S->C 0xB559`: Response to `ItemChestHistoryRequest` (`0x7559`).
/// Byte-verified against `sro_client.exe` v1.696 (`0x00DE4F60`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB559)]
pub enum ItemChestHistoryResponse {
    #[silkroad(value = 1)]
    Success {
        total_pages: u32,
        #[silkroad(when = "total_pages != 0")]
        page: Option<ItemChestHistoryPage>,
    },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

/// `C->S 0x355C`: Sent by client when closing the HUD Item Chest window (`0xCE`).
/// Byte-verified against `sro_client.exe` v1.696 (`0x00D3D430`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x355C)]
pub struct ItemChestClose;

pub trait ItemChestPacketRegistryExt {
    fn register_item_chest_packets(self) -> Self;
}

impl ItemChestPacketRegistryExt for PacketRegistryBuilder {
    fn register_item_chest_packets(self) -> Self {
        self.register::<ItemChestNotify>()
            .register::<ItemChestListRequest>()
            .register::<ItemChestListResponse>()
            .register::<ItemChestPushUpdate>()
            .register::<ItemChestClaimRequest>()
            .register::<ItemChestClaimResponse>()
            .register::<ItemChestHistoryRequest>()
            .register::<ItemChestHistoryResponse>()
            .register::<ItemChestClose>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{ExpendableItemContentData, ItemContentData, RentInfo};
    use bytes::BytesMut;
    use skrillax_serde::SerdeContext;

    #[test]
    fn item_chest_list_response_event_entry_wire_layout() {
        let ctx = SerdeContext::default();
        let resp = ItemChestListResponse::Success {
            total_pages: 1,
            current_page: 1,
            entries: vec![ItemChestEntry {
                serial_id: 7,
                item: ItemChestEntryItem::Event { item_ref_id: 12 },
                amount: 50,
                timestamp: 1_700_000_000,
            }],
        };

        let mut buf = BytesMut::new();
        resp.write_to(&mut buf, &ctx).unwrap();

        let mut expected = Vec::new();
        expected.push(1u8); // result = Success
        expected.push(1u8); // total_pages
        expected.push(1u8); // current_page
        expected.push(1u8); // count
        expected.extend_from_slice(&7u64.to_le_bytes()); // serial_id
        expected.extend_from_slice(&3u32.to_le_bytes()); // source_type = Event
        expected.extend_from_slice(&12u32.to_le_bytes()); // item_ref_id
        expected.extend_from_slice(&50u32.to_le_bytes()); // amount
        expected.extend_from_slice(&1_700_000_000u64.to_le_bytes()); // timestamp
        assert_eq!(&buf[..], &expected[..]);

        let mut slice: &[u8] = &buf[..];
        let decoded = ItemChestListResponse::read_from(&mut slice, &ctx).unwrap();
        assert_eq!(decoded, resp);
        assert!(slice.is_empty());
    }

    #[test]
    fn item_chest_list_response_web_mall_utf16_wire_layout() {
        let ctx = SerdeContext::default();
        let resp = ItemChestListResponse::Success {
            total_pages: 1,
            current_page: 1,
            entries: vec![ItemChestEntry {
                serial_id: 9,
                item: ItemChestEntryItem::WebMall {
                    name: "Hi".to_string(),
                },
                amount: 1,
                timestamp: 100,
            }],
        };

        let mut buf = BytesMut::new();
        resp.write_to(&mut buf, &ctx).unwrap();

        let mut expected = Vec::new();
        expected.extend_from_slice(&[1, 1, 1, 1]);
        expected.extend_from_slice(&9u64.to_le_bytes());
        expected.extend_from_slice(&1u32.to_le_bytes()); // source_type = WebMall
        expected.extend_from_slice(&2u16.to_le_bytes()); // UTF-16 char count = 2
        expected.extend_from_slice(&[b'H', 0, b'i', 0]); // UTF-16LE "Hi"
        expected.extend_from_slice(&1u32.to_le_bytes());
        expected.extend_from_slice(&100u64.to_le_bytes());
        assert_eq!(&buf[..], &expected[..]);
    }

    #[test]
    fn item_chest_claim_response_wire_layout() {
        let ctx = SerdeContext::default();
        let resp = ItemChestClaimResponse::Success {
            items: vec![ItemChestClaimedSlot {
                slot: 17,
                item: ItemInfo {
                    rent: RentInfo::Empty,
                    content: ItemContentData::new_expendable(12, ExpendableItemContentData::new(50)),
                },
            }],
        };
        let mut buf = BytesMut::new();
        resp.write_to(&mut buf, &ctx).unwrap();
        // [result=1, count=1u32, slot=17, rent=0u32, ref_id=12u32, stack=50u16]
        assert_eq!(&buf[..], &[1, 1, 0, 0, 0, 17, 0, 0, 0, 0, 12, 0, 0, 0, 50, 0]);
    }

    #[test]
    fn item_chest_history_response_empty_and_populated_wire_layout() {
        let ctx = SerdeContext::default();

        // Empty history: total_pages == 0 MUST omit count byte.
        let empty = ItemChestHistoryResponse::Success {
            total_pages: 0,
            page: None,
        };
        let mut buf = BytesMut::new();
        empty.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[1, 0, 0, 0, 0]);
        let mut slice: &[u8] = &buf[..];
        assert_eq!(ItemChestHistoryResponse::read_from(&mut slice, &ctx).unwrap(), empty);

        // Populated history: UTF-16LE item_name, u8 amount, narrow char_name, u32 source_type, u64 timestamp.
        let pop = ItemChestHistoryResponse::Success {
            total_pages: 1,
            page: Some(ItemChestHistoryPage {
                entries: vec![ItemChestHistoryEntry {
                    item_name: "MP".to_string(),
                    amount: 50,
                    character_name: "Hero".to_string(),
                    source_type: ITEM_CHEST_SOURCE_EVENT,
                    timestamp: 1_700_000_000,
                }],
            }),
        };
        buf.clear();
        pop.write_to(&mut buf, &ctx).unwrap();

        let mut expected = Vec::new();
        expected.push(1u8); // result
        expected.extend_from_slice(&1u32.to_le_bytes()); // total_pages
        expected.push(1u8); // count
        expected.extend_from_slice(&2u16.to_le_bytes()); // UTF-16 char len
        expected.extend_from_slice(&[b'M', 0, b'P', 0]); // UTF-16LE "MP"
        expected.push(50u8); // amount
        expected.extend_from_slice(&4u16.to_le_bytes()); // narrow char len
        expected.extend_from_slice(b"Hero");
        expected.extend_from_slice(&3u32.to_le_bytes()); // source_type
        expected.extend_from_slice(&1_700_000_000u64.to_le_bytes()); // timestamp
        assert_eq!(&buf[..], &expected[..]);

        let mut slice: &[u8] = &buf[..];
        assert_eq!(ItemChestHistoryResponse::read_from(&mut slice, &ctx).unwrap(), pop);
    }

    #[test]
    fn item_chest_requests_and_empty_packets_wire_layout() {
        let ctx = SerdeContext::default();
        let mut buf = BytesMut::new();

        ItemChestNotify.write_to(&mut buf, &ctx).unwrap();
        assert!(buf.is_empty());

        ItemChestClose.write_to(&mut buf, &ctx).unwrap();
        assert!(buf.is_empty());

        ItemChestListRequest { page: 2 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[2]);

        buf.clear();
        ItemChestClaimRequest { serial_id: 42 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &42u64.to_le_bytes());

        buf.clear();
        ItemChestClaimRequest::TAKE_ALL.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[0; 8]);
        assert_eq!(ItemChestClaimRequest::read_from(&mut &buf[..], &ctx).unwrap(), ItemChestClaimRequest::TAKE_ALL);

        buf.clear();
        ItemChestHistoryRequest { page: 3 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &3u32.to_le_bytes());
    }
}
