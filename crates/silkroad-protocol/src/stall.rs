//! Player stalls of the official 1.696 client. See docs/systems/stalls.md for
//! the client address behind every layout. The search over all stalls is in
//! stall_network.rs.
use crate::inventory::{ItemContentData, RentInfo};
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};

/// The stall window has ten places (00CA7D90 loops from 0 to 9).
pub const STALL_SLOTS: usize = 10;
/// Ends an item list (00D9E280 and 00DB4CC0).
const LIST_END: u8 = 0xFF;

/// 00D45DE0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70B1)]
pub struct StallCreate {
    pub title: String,
    pub greeting: String,
}

/// 00D3D380.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70B2)]
pub struct StallClose;

/// 00D41AA0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70B3)]
pub struct StallEnter {
    pub owner: u32,
}

/// 00D484D0. The client names only the place. The server knows the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70B4)]
pub struct StallBuy {
    pub slot: u8,
}

/// 00D41DD0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70B5)]
pub struct StallLeave;

/// 00D48580.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x70BA)]
pub enum StallUpdate {
    #[silkroad(value = 1)]
    Change { slot: u8, amount: u16, price: u64 },
    #[silkroad(value = 2)]
    Add {
        slot: u8,
        /// Counted like every bag position on the wire. The first bag slot is 17.
        bag_slot: u8,
        amount: u16,
        price: u64,
        category: u32,
    },
    #[silkroad(value = 3)]
    Remove { slot: u8 },
    /// The writer knows this kind, but none of its callers uses it.
    #[silkroad(value = 4)]
    Network { mode: u8 },
    #[silkroad(value = 5)]
    Open { open: u8 },
    #[silkroad(value = 6)]
    Greeting { text: String },
    #[silkroad(value = 7)]
    Title { text: String },
}

/// Codes of error category 10 that 00CD7100 and the code after it translate.
pub mod error {
    pub const INVALID_PRICE: u16 = 0x3C08;
    pub const NOTHING_TO_SELL: u16 = 0x3C0C;
    pub const MARKET_CLOSED: u16 = 0x3C0E;
    pub const NOT_ENOUGH_GOLD: u16 = 0x3C11;
    pub const INVENTORY_FULL: u16 = 0x3C12;
    pub const HOST_LEFT: u16 = 0x3C15;
    pub const BUSY: u16 = 0x3C16;
    pub const CLOSED_BY_HOST: u16 = 0x3C17;
    pub const MARKET_FULL: u16 = 0x3C18;
    pub const INVALID_HOST_STATE: u16 = 0x3C2B;
    pub const RIDING: u16 = 0x3C34;
    pub const NAME_NOT_ALLOWED: u16 = 0x3C38;
    /// "Cannot open a stall under job status." (00CD732D)
    pub const JOB_OUTFIT: u16 = 0x3C3B;
    pub const ITEM_LOCKED: u16 = 0x3C56;
}

/// 00DA30C0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB0B1)]
pub enum StallCreateResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00D9B4E0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB0B2)]
pub enum StallCloseResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00DA27C0. Closes the stall window of a visitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB0B5)]
pub enum StallLeaveResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct StallGood {
    pub slot: u8,
    pub rent: RentInfo,
    pub content: ItemContentData,
    pub bag_slot: u8,
    pub amount: u16,
    pub price: u64,
}

/// Rows up to a place of 0xFF.
#[derive(Clone, Debug, Default)]
pub struct StallGoods(pub Vec<StallGood>);

impl ByteSize for StallGoods {
    fn byte_size(&self) -> usize {
        self.0.iter().map(ByteSize::byte_size).sum::<usize>() + 1
    }
}

impl Serialize for StallGoods {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        for good in &self.0 {
            good.write_to(writer, ctx)?;
        }
        LIST_END.write_to(writer, ctx)
    }
}

impl Deserialize for StallGoods {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let mut goods = Vec::new();
        loop {
            let slot = u8::read_from(reader, ctx)?;
            if slot == LIST_END {
                return Ok(Self(goods));
            }
            if goods.len() == STALL_SLOTS {
                return Err(SerializationError::LengthOutOfRange {
                    field: "stall goods",
                    actual: goods.len() + 1,
                    maximum: STALL_SLOTS as u64,
                    width: 1,
                });
            }
            goods.push(StallGood {
                slot,
                rent: Deserialize::read_from(reader, ctx)?,
                content: Deserialize::read_from(reader, ctx)?,
                bag_slot: Deserialize::read_from(reader, ctx)?,
                amount: Deserialize::read_from(reader, ctx)?,
                price: Deserialize::read_from(reader, ctx)?,
            });
        }
    }
}

/// 00D9E280. The client adds itself to the visitors, so leave the entrant out.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB0B3)]
pub enum StallEnterResponse {
    #[silkroad(value = 1)]
    Success {
        owner: u32,
        greeting: String,
        open: u8,
        network: u8,
        goods: StallGoods,
        visitors: Vec<u32>,
    },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00D99810. The buyer's client copies the good into its first free bag slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB0B4)]
pub enum StallBuyResponse {
    #[silkroad(value = 1)]
    Success { slot: u8 },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum StallUpdated {
    #[silkroad(value = 1)]
    Changed { slot: u8, amount: u16, price: u64 },
    #[silkroad(value = 2)]
    Added { goods: StallGoods },
    #[silkroad(value = 3)]
    Removed { goods: StallGoods },
    #[silkroad(value = 4)]
    Network { mode: u8 },
    #[silkroad(value = 5)]
    Open { open: u8 },
    #[silkroad(value = 6)]
    Greeting { text: String },
    #[silkroad(value = 7)]
    Title,
}

/// 00DA2AA0. The owner and every visitor receive the same body.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB0BA)]
pub enum StallUpdateResponse {
    #[silkroad(value = 1)]
    Success { change: StallUpdated },
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

/// 00D9BBE0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x30B7)]
pub enum StallEvent {
    #[silkroad(value = 1)]
    Left { visitor: u32 },
    #[silkroad(value = 2)]
    Entered { visitor: u32 },
    /// The owner's client takes the sold amount out of its own bag.
    #[silkroad(value = 3)]
    Sold { slot: u8, buyer: String, goods: StallGoods },
}

/// The part that a player spawn (00A114E0) and 30B8 (00D9C270) share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct StallSign {
    pub title: String,
    /// Stored at +0x87C. Zero is the ordinary stall.
    pub decoration: u32,
}

/// 00D9C270. The owner needs it too: B0B1 alone does not mark their character.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x30B8)]
pub struct StallCreated {
    pub owner: u32,
    pub sign: StallSign,
}

/// 00D9BB30. The client reads the reason and does not use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x30B9)]
pub struct StallClosed {
    pub owner: u32,
    pub reason: u16,
}

/// 00D9C4F0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x30BB)]
pub struct StallTitle {
    pub owner: u32,
    pub title: String,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    crate::stall_network::register(builder)
        .register_incoming::<StallCreate>()
        .register_incoming::<StallClose>()
        .register_incoming::<StallEnter>()
        .register_incoming::<StallBuy>()
        .register_incoming::<StallLeave>()
        .register_incoming::<StallUpdate>()
        .register_outgoing::<StallCreateResponse>()
        .register_outgoing::<StallCloseResponse>()
        .register_outgoing::<StallEnterResponse>()
        .register_outgoing::<StallBuyResponse>()
        .register_outgoing::<StallLeaveResponse>()
        .register_outgoing::<StallUpdateResponse>()
        .register_outgoing::<StallEvent>()
        .register_outgoing::<StallCreated>()
        .register_outgoing::<StallClosed>()
        .register_outgoing::<StallTitle>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec_test::exact;
    use crate::inventory::ExpendableItemContentData;

    const UID: u32 = 0x01020304;

    fn potions() -> StallGoods {
        StallGoods(vec![StallGood {
            slot: 3,
            rent: RentInfo::Empty,
            content: ItemContentData::new_expendable(4, ExpendableItemContentData::new(18)),
            bag_slot: 21,
            amount: 18,
            price: 0x0102,
        }])
    }

    const POTIONS: [u8; 23] = [
        3, 0, 0, 0, 0, 4, 0, 0, 0, 18, 0, 21, 18, 0, 2, 1, 0, 0, 0, 0, 0, 0, 0xFF,
    ];

    fn with(head: &[u8], tail: &[u8]) -> Vec<u8> {
        [head, &POTIONS, tail].concat()
    }

    #[test]
    fn requests_match_the_client_writers() {
        exact(
            0x70B1,
            StallCreate { title: "ab".into(), greeting: "c".into() },
            &[2, 0, b'a', b'b', 1, 0, b'c'],
        );
        exact(0x70B2, StallClose, &[]);
        exact(0x70B3, StallEnter { owner: UID }, &[4, 3, 2, 1]);
        exact(0x70B4, StallBuy { slot: 9 }, &[9]);
        exact(0x70B5, StallLeave, &[]);
        exact(
            0x70BA,
            StallUpdate::Change { slot: 1, amount: 2, price: 3 },
            &[1, 1, 2, 0, 3, 0, 0, 0, 0, 0, 0, 0],
        );
        exact(
            0x70BA,
            StallUpdate::Add { slot: 1, bag_slot: 17, amount: 2, price: 3, category: 42 },
            &[2, 1, 17, 2, 0, 3, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0],
        );
        exact(0x70BA, StallUpdate::Remove { slot: 1 }, &[3, 1]);
        exact(0x70BA, StallUpdate::Network { mode: 1 }, &[4, 1]);
        exact(0x70BA, StallUpdate::Open { open: 1 }, &[5, 1]);
        exact(0x70BA, StallUpdate::Greeting { text: "a".into() }, &[6, 1, 0, b'a']);
        exact(0x70BA, StallUpdate::Title { text: "a".into() }, &[7, 1, 0, b'a']);
    }

    #[test]
    fn replies_match_the_client_readers() {
        exact(0xB0B1, StallCreateResponse::Success, &[1]);
        exact(0xB0B1, StallCreateResponse::Failure { code: error::BUSY }, &[2, 0x16, 0x3C]);
        exact(0xB0B2, StallCloseResponse::Success, &[1]);
        exact(0xB0B5, StallLeaveResponse::Success, &[1]);
        exact(0xB0B4, StallBuyResponse::Success { slot: 3 }, &[1, 3]);
        exact(0xB0B4, StallBuyResponse::Failure { code: error::NOT_ENOUGH_GOLD }, &[2, 0x11, 0x3C]);
        exact(
            0xB0B3,
            StallEnterResponse::Success {
                owner: UID,
                greeting: "a".into(),
                open: 1,
                network: 0,
                goods: potions(),
                visitors: vec![7],
            },
            &with(&[1, 4, 3, 2, 1, 1, 0, b'a', 1, 0], &[1, 7, 0, 0, 0]),
        );
        let ok = |change| StallUpdateResponse::Success { change };
        exact(
            0xB0BA,
            ok(StallUpdated::Changed { slot: 3, amount: 2, price: 1 }),
            &[1, 1, 3, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0],
        );
        exact(0xB0BA, ok(StallUpdated::Added { goods: potions() }), &with(&[1, 2], &[]));
        exact(0xB0BA, ok(StallUpdated::Removed { goods: StallGoods::default() }), &[1, 3, 0xFF]);
        exact(0xB0BA, ok(StallUpdated::Network { mode: 0 }), &[1, 4, 0]);
        exact(0xB0BA, ok(StallUpdated::Open { open: 1 }), &[1, 5, 1]);
        exact(0xB0BA, ok(StallUpdated::Greeting { text: "a".into() }), &[1, 6, 1, 0, b'a']);
        exact(0xB0BA, ok(StallUpdated::Title), &[1, 7]);
    }

    #[test]
    fn announcements_match_the_client_readers() {
        exact(0x30B7, StallEvent::Left { visitor: UID }, &[1, 4, 3, 2, 1]);
        exact(0x30B7, StallEvent::Entered { visitor: UID }, &[2, 4, 3, 2, 1]);
        exact(
            0x30B7,
            StallEvent::Sold { slot: 0, buyer: "ab".into(), goods: potions() },
            &with(&[3, 0, 2, 0, b'a', b'b'], &[]),
        );
        let sign = StallSign { title: "a".into(), decoration: 0 };
        exact(0x30B8, StallCreated { owner: UID, sign }, &[4, 3, 2, 1, 1, 0, b'a', 0, 0, 0, 0]);
        exact(0x30B9, StallClosed { owner: UID, reason: 1 }, &[4, 3, 2, 1, 1, 0]);
        exact(0x30BB, StallTitle { owner: UID, title: "a".into() }, &[4, 3, 2, 1, 1, 0, b'a']);
    }

    #[test]
    fn a_list_never_holds_more_than_the_window() {
        let one = &POTIONS[..22];
        let mut bytes = one.repeat(STALL_SLOTS + 1);
        bytes.push(LIST_END);
        let ctx = SerdeContext::default();
        assert!(StallGoods::read_from(&mut bytes.as_slice(), &ctx).is_err());
        assert!(StallGoods::read_from(&mut &bytes[22..], &ctx).is_ok());
    }
}
