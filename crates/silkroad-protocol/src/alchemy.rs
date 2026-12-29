//! iSRO 1.696 alchemy. Native requests contain bag slots, never rates or
//! output item IDs. The wire index already includes the 17 equipment cells.
use crate::inventory::{EquipmentItemContentData, RentInfo};
use skrillax_packet::Packet;
use skrillax_serde::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum AlchemyAction {
    #[silkroad(value = 1)]
    Stop,
    #[silkroad(value = 2)]
    Combine { method: u8, slots: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7150)]
pub struct ReinforceRequest {
    pub action: AlchemyAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7151)]
pub struct StoneRequest {
    pub action: AlchemyAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7155)]
pub struct ProcessRequest {
    pub action: AlchemyAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7157)]
pub struct DismantleRequest {
    pub slots: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct AlchemyItem {
    pub rent: RentInfo,
    pub res_id: u32,
    pub equipment: EquipmentItemContentData,
}

// 00DA3320 compares the old and new item. Only a failed roll is followed
// by a destruction flag. A destroyed item has no replacement record.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum ReinforceResult {
    #[silkroad(value = 1)]
    Stopped,
    #[silkroad(value = 2)]
    Finished {
        success: u8,
        method: u8,
        slot: u8,
        #[silkroad(when = "success == 0")]
        destroyed: Option<u8>,
        #[silkroad(when = "destroyed != Some(1)")]
        item: Option<AlchemyItem>,
    },
}

// B151 effect 2 reads a length-prefixed option code (00D97DE0) before
// the two values, bag slot and equipment record (00D9B5A0).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct StoneChange {
    pub option_code: String,
    pub before: u32,
    pub after: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum StoneResult {
    #[silkroad(value = 1)]
    Stopped,
    #[silkroad(value = 2)]
    Finished {
        success: u8,
        effect: u8,
        #[silkroad(when = "effect == 2")]
        changed: Option<StoneChange>,
        slot: u8,
        item: AlchemyItem,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum ProcessResult {
    #[silkroad(value = 1)]
    Stopped,
    #[silkroad(value = 2)]
    Finished { method: u8, result_id: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB150)]
pub enum ReinforceResponse {
    #[silkroad(value = 1)]
    Accepted(ReinforceResult),
    #[silkroad(value = 2)]
    Rejected { error_code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB151)]
pub enum StoneResponse {
    #[silkroad(value = 1)]
    Accepted(StoneResult),
    #[silkroad(value = 2)]
    Rejected { error_code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB155)]
pub enum ProcessResponse {
    #[silkroad(value = 1)]
    Accepted(ProcessResult),
    #[silkroad(value = 2)]
    Rejected { error_code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB157)]
pub enum DismantleResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Rejected { error_code: u16 },
}

// 00D48E20, 00D48C40, 00D483C0 and 00D482B0. A socket index is
// zero based, unlike the inventory locations immediately before it.
#[derive(Copy, Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x716A)]
pub enum SocketRequest {
    #[silkroad(value = 1)]
    Stop { method: u8 },
    #[silkroad(value = 2)]
    Insert {
        method: u8,
        target: u8,
        stone: u8,
        index: u8,
    },
    #[silkroad(value = 3)]
    Make { method: u8, target: u8, index: u8 },
    #[silkroad(value = 4)]
    Remove { method: u8, target: u8, index: u8 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB16A)]
pub enum SocketResponse {
    #[silkroad(value = 1)]
    Accepted(SocketResult),
    #[silkroad(value = 2)]
    Rejected { action: u8, error_code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum SocketResult {
    #[silkroad(value = 1)]
    Stopped { method: u8 },
    #[silkroad(value = 2)]
    Inserted { slot: u8, item: AlchemyItem },
    #[silkroad(value = 3)]
    Made { slot: u8, item: AlchemyItem },
    #[silkroad(value = 4)]
    Removed { slot: u8, item: AlchemyItem },
}

// 00E1E730 and 00EC25D0 use a separate channel for grade or rank changes.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7568)]
pub enum UpgradeRequest {
    #[silkroad(value = 1)]
    Apply { method: u8, slots: Vec<u8> },
    #[silkroad(value = 2)]
    Cancel { method: u8 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct UpgradeDebit {
    pub slot: u8,
    pub remaining: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum UpgradeResult {
    #[silkroad(value = 1)]
    Finished {
        costs: Vec<UpgradeDebit>,
        result_id: u32,
        target: u8,
        material: u8,
        #[silkroad(when = "result_id != 0")]
        item: Option<AlchemyItem>,
    },
    #[silkroad(value = 2)]
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB568)]
pub enum UpgradeResponse {
    #[silkroad(value = 1)]
    Accepted { method: u8, result: UpgradeResult },
    #[silkroad(value = 2)]
    Rejected { method: u8, error_code: u16 },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::*;
    use bytes::BytesMut;

    fn bytes(packet: &impl Serialize) -> Vec<u8> {
        let mut buf = BytesMut::new();
        packet.write_to(&mut buf, &SerdeContext::default()).unwrap();
        buf.to_vec()
    }

    #[test]
    fn request_shapes_and_short_reads() {
        let mut raw = &[2u8, 3, 3, 17, 18, 19][..];
        let request = ReinforceRequest::read_from(&mut raw, &SerdeContext::default()).unwrap();
        assert!(raw.is_empty());
        assert_eq!(bytes(&request), [2, 3, 3, 17, 18, 19]);
        assert_eq!(
            bytes(&StoneRequest {
                action: AlchemyAction::Stop
            }),
            [1]
        );
        assert_eq!(
            bytes(&ProcessRequest {
                action: AlchemyAction::Combine {
                    method: 2,
                    slots: vec![17, 18, 19, 20, 21],
                }
            }),
            [2, 2, 5, 17, 18, 19, 20, 21]
        );
        assert_eq!(bytes(&DismantleRequest { slots: vec![21, 22] }), [2, 21, 22]);
        assert_eq!(
            bytes(&SocketRequest::Make {
                method: 8,
                target: 17,
                index: 0
            }),
            [3, 8, 17, 0]
        );
        assert_eq!(
            bytes(&SocketRequest::Insert {
                method: 9,
                target: 17,
                stone: 21,
                index: 2
            }),
            [2, 9, 17, 21, 2]
        );
        assert_eq!(
            bytes(&SocketResponse::Rejected {
                action: 4,
                error_code: 0x181e
            }),
            [2, 4, 0x1e, 0x18]
        );
        assert_eq!(
            bytes(&InventoryItemBindingData::sockets(&[-1, 0, (26599 << 32) | 400])),
            [1, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 144, 1, 0, 0, 231, 103, 0, 0]
        );
        assert_eq!(
            bytes(&UpgradeRequest::Apply {
                method: 20,
                slots: vec![17, 23]
            }),
            [1, 20, 2, 17, 23]
        );
        assert_eq!(
            bytes(&UpgradeResponse::Accepted {
                method: 23,
                result: UpgradeResult::Finished {
                    costs: vec![UpgradeDebit { slot: 23, remaining: 9 }],
                    result_id: 0,
                    target: 17,
                    material: 23,
                    item: None
                }
            }),
            [1, 23, 1, 1, 23, 9, 0, 0, 0, 0, 0, 17, 23]
        );
        for short in [&[2u8, 3, 2, 17][..], &[3], &[2, 1]] {
            assert!(ReinforceRequest::read_from(&mut &short[..], &SerdeContext::default()).is_err());
        }
    }

    #[test]
    fn feather_pen_name_precedes_values_slot_and_equipment() {
        let binding = |kind| InventoryItemBindingData::new(kind, 0);
        let item = AlchemyItem {
            rent: RentInfo::Empty,
            res_id: 71,
            equipment: EquipmentItemContentData::new(
                0, 0, 24, vec![InventoryItemMagicData { packed: (3u64 << 32) | 11 }],
                binding(1), binding(2), binding(3), binding(4),
            ),
        };
        let response = |effect, changed| StoneResponse::Accepted(StoneResult::Finished {
            success: 1, effect, changed, slot: 17, item: item.clone(),
        });
        let change = StoneChange { option_code: "MATTR_STR".into(), before: 1, after: 3 };
        let result = response(2, Some(change.clone()));
        let wire = bytes(&result);
        assert_eq!(wire.len(), result.byte_size());
        assert_eq!(&wire[..6], &[1, 2, 1, 2, 9, 0]);
        assert_eq!(&wire[6..15], b"MATTR_STR");
        assert_eq!(&wire[15..24], &[1, 0, 0, 0, 3, 0, 0, 0, 17]);
        assert_eq!(&wire[24..], bytes(&item));
        let mut input = wire.as_slice();
        let decoded = StoneResponse::read_from(&mut input, &SerdeContext::default()).unwrap();
        assert!(input.is_empty());
        assert!(matches!(decoded, StoneResponse::Accepted(StoneResult::Finished {
            changed: Some(c), slot: 17, item, ..
        }) if c == change && item.res_id == 71 && item.equipment.magic[0].packed == (3u64 << 32) | 11));
        for effect in [0, 1] {
            let ordinary = bytes(&response(effect, None));
            assert_eq!(&ordinary[..5], &[1, 2, 1, effect, 17]);
            assert_eq!(&ordinary[5..], &wire[24..]);
        }
    }

    #[test]
    fn complete_equipment_record_and_destruction_layout() {
        let result = |success, destroyed, item| {
            ReinforceResponse::Accepted(ReinforceResult::Finished {
                success,
                method: 3,
                slot: 17,
                destroyed,
                item,
            })
        };
        assert_eq!(bytes(&result(0, Some(1), None)), [1, 2, 0, 3, 17, 1]);
        assert_eq!(bytes(&StoneResponse::Rejected { error_code: 0x5423 }), [2, 0x23, 0x54]);
        assert_eq!(
            bytes(&ProcessResponse::Accepted(ProcessResult::Finished {
                method: 2,
                result_id: 0x1020304
            })),
            [1, 2, 2, 4, 3, 2, 1]
        );
        assert_eq!(bytes(&DismantleResponse::Success), [1]);
        let equipment = EquipmentItemContentData::new(
            5,
            42,
            83,
            vec![InventoryItemMagicData {
                packed: (7u64 << 32) | 123,
            }],
            InventoryItemBindingData::new(1, 0),
            InventoryItemBindingData::advanced(2),
            InventoryItemBindingData::new(3, 0),
            InventoryItemBindingData::new(4, 0),
        );
        let wire = bytes(&equipment);
        let mut input = &wire[..];
        let decoded = EquipmentItemContentData::read_from(&mut input, &SerdeContext::default()).unwrap();
        assert!(input.is_empty());
        assert_eq!(decoded.magic[0].packed, (7u64 << 32) | 123);
        assert_eq!(decoded.bindings_2.entries[0].packed, 2u64 << 32);
        assert_eq!(
            &wire[wire.len() - 26..],
            &[1, 123, 0, 0, 0, 7, 0, 0, 0, 1, 0, 2, 1, 0, 0, 0, 0, 0, 2, 0, 0, 0, 3, 0, 4, 0]
        );
        let item = AlchemyItem {
            rent: RentInfo::Empty,
            res_id: 5,
            equipment,
        };
        let success = bytes(&result(1, None, Some(item.clone())));
        assert_eq!(&success[..13], &[1, 2, 1, 3, 17, 0, 0, 0, 0, 5, 0, 0, 0]);
        assert_eq!(&success[13..], wire.as_slice());
        let failed = bytes(&result(0, Some(0), Some(item)));
        assert_eq!(&failed[..6], &[1, 2, 0, 3, 17, 0]);
        assert_eq!(&failed[6..], &success[5..]);
    }
}
