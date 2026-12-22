//! Player exchange packet bodies for iSRO 1.696. The invitation uses 3080 in
//! both directions. Inventory operations 04, 05 and 0D carry changes to offers.
//! See docs/player-trading.md for handler evidence and activation constraints.

use crate::inventory::InventoryItemData;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

pub const OFFER_SLOTS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7081)]
pub struct ExchangeInvite {
    pub target: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB081)]
pub enum ExchangeInviteResponse {
    #[silkroad(value = 1)]
    Success { peer: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7082)]
pub struct ExchangeConfirm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB082)]
pub enum ExchangeConfirmResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7083)]
pub struct ExchangeApprove;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB083)]
pub enum ExchangeApproveResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7084)]
pub struct ExchangeCancel;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB084)]
pub enum ExchangeCancelResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3085)]
pub struct ExchangeStarted {
    pub peer: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3086)]
pub struct ExchangePeerConfirmed;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3087)]
pub struct ExchangeCompleted;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3088)]
pub struct ExchangeCancelled {
    pub reason: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3089)]
pub enum ExchangePeerUpdate {
    #[silkroad(value = 1)]
    Item(InventoryItemData),
    #[silkroad(value = 2)]
    Gold { amount: u64 },
}

// 00DC4CA0 compares the leading UID with the local player before consuming
// each row. Select the layout by recipient. Do not register both as readers.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct LocalOfferRow {
    pub inventory_slot: u8,
    pub item: InventoryItemData,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x308C)]
pub struct ExchangeLocalItems {
    pub owner: u32,
    pub rows: Vec<LocalOfferRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x308C)]
pub struct ExchangePeerItems {
    pub owner: u32,
    pub rows: Vec<InventoryItemData>,
}

/// Extend an agent registry that already owns 3080 (party) and 7034/B034
/// (inventory). Only the peer layout is used for removal refreshes.
pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<ExchangeInvite>()
        .register_incoming::<ExchangeConfirm>()
        .register_incoming::<ExchangeApprove>()
        .register_incoming::<ExchangeCancel>()
        .register_outgoing::<ExchangeInviteResponse>()
        .register_outgoing::<ExchangeConfirmResponse>()
        .register_outgoing::<ExchangeApproveResponse>()
        .register_outgoing::<ExchangeCancelResponse>()
        .register_outgoing::<ExchangeStarted>()
        .register_outgoing::<ExchangePeerConfirmed>()
        .register_outgoing::<ExchangeCompleted>()
        .register_outgoing::<ExchangeCancelled>()
        .register_outgoing::<ExchangePeerUpdate>()
        .register_outgoing::<ExchangePeerItems>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        ExpendableItemContentData, InventoryOperation, InventoryOperationRequest as Op, InventoryOperationResponseData as Ack,
        InventoryOperationResult, ItemContentData, RentInfo,
    };
    use crate::party::{InvitationAnswer, PartyInvitation};
    use skrillax_serde::SerdeContext;

    #[test]
    fn exchange_registry_coexists_with_shared_party_and_inventory_packets() {
        use crate::inventory::InventoryPacketRegistryExt;
        use skrillax_stream::registry::PacketRegistry;
        let shared = crate::party::register_agent_packets(PacketRegistry::builder()).register_inventory_packets();
        register_agent_packets(shared).build().expect("duplicate exchange registration");
    }

    fn exact<T: Serialize + Deserialize + ByteSize + Packet>(op: u16, value: T, expected: &[u8]) {
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        assert_eq!(T::ID, op);
        value.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], expected);
        assert_eq!(value.byte_size(), bytes.len());
        let mut input = expected;
        let decoded = T::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        bytes.clear();
        decoded.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], expected);
        if !expected.is_empty() {
            let mut short = &expected[..expected.len() - 1];
            assert!(T::read_from(&mut short, &ctx).is_err());
        }
    }

    #[test]
    fn invitation_and_two_stage_controls() {
        let uid = 0x01020304;
        exact(0x7081, ExchangeInvite { target: uid }, &[4, 3, 2, 1]);
        exact(0x3080, PartyInvitation::Exchange { inviter: uid }, &[1, 4, 3, 2, 1]);
        for answer in [0, 1] {
            exact(0x3080, InvitationAnswer::Accept { answer }, &[1, answer]);
        }
        exact(0xB081, ExchangeInviteResponse::Success { peer: uid }, &[1, 4, 3, 2, 1]);
        exact(0xB081, ExchangeInviteResponse::Failure { reason: 0x183a }, &[2, 0x3a, 0x18]);
        exact(0x3085, ExchangeStarted { peer: uid }, &[4, 3, 2, 1]);
        exact(0x7082, ExchangeConfirm, &[]);
        exact(0xB082, ExchangeConfirmResponse::Success, &[1]);
        exact(0x3086, ExchangePeerConfirmed, &[]);
        exact(0x7083, ExchangeApprove, &[]);
        exact(0xB083, ExchangeApproveResponse::Success, &[1]);
        exact(0x3087, ExchangeCompleted, &[]);
        exact(0x7084, ExchangeCancel, &[]);
        exact(0xB084, ExchangeCancelResponse::Success, &[1]);
        exact(0x3088, ExchangeCancelled { reason: 0x182b }, &[0x2b, 0x18]);
        exact(0xB083, ExchangeApproveResponse::Failure { reason: 0x182b }, &[2, 0x2b, 0x18]);
    }

    #[test]
    fn native_storage_errors_and_decline_round_trip() {
        use crate::inventory::InventoryOperationError as Failure;
        exact(0x3080, InvitationAnswer::Decline { reason: 0x1828 }, &[2, 0x28, 0x18]);
        for (reason, byte) in [
            (Failure::TradeOfferFull, 0x21),
            (Failure::TradeInventoryFull, 0x22),
            (Failure::TradeItemMissing, 0x23),
            (Failure::CannotTrade, 0x3a),
        ] {
            exact(0xB034, InventoryOperationResult::Failure(reason), &[2, byte, 0x18]);
        }
    }

    fn potion() -> InventoryItemData {
        InventoryItemData::new(3, RentInfo::Empty,
            ItemContentData::new_expendable(4, ExpendableItemContentData::new(18)))
    }

    #[test]
    fn offers_have_distinct_request_owner_and_peer_layouts() {
        let amount = 0x0102030405060708;
        exact(0x7034, InventoryOperation { data: Op::OfferItem { inventory_slot: 17 } }, &[4, 17]);
        exact(0xB034, InventoryOperationResult::Success(Ack::OfferItem {
            inventory_slot: 17, trade_slot: 3,
        }), &[1, 4, 17, 3]);
        exact(0x7034, InventoryOperation { data: Op::RemoveOffer { trade_slot: 3 } }, &[5, 3]);
        exact(0xB034, InventoryOperationResult::Success(Ack::RemoveOffer { trade_slot: 3 }), &[1, 5, 3]);
        exact(0x7034, InventoryOperation { data: Op::OfferGold { amount } }, &[13, 8, 7, 6, 5, 4, 3, 2, 1]);
        exact(0xB034, InventoryOperationResult::Success(Ack::OfferGold { amount }), &[1, 13, 8, 7, 6, 5, 4, 3, 2, 1]);
        exact(0x3089, ExchangePeerUpdate::Gold { amount }, &[2, 8, 7, 6, 5, 4, 3, 2, 1]);
        exact(0x3089, ExchangePeerUpdate::Item(potion()), &[1, 3, 0, 0, 0, 0, 4, 0, 0, 0, 18, 0]);
        exact(0x308C, ExchangeLocalItems {
            owner: 7, rows: vec![LocalOfferRow { inventory_slot: 17, item: potion() }],
        }, &[7, 0, 0, 0, 1, 17, 3, 0, 0, 0, 0, 4, 0, 0, 0, 18, 0]);
        exact(0x308C, ExchangePeerItems { owner: 8, rows: vec![potion()] },
            &[8, 0, 0, 0, 1, 3, 0, 0, 0, 0, 4, 0, 0, 0, 18, 0]);
        exact(0x308C, ExchangePeerItems { owner: 8, rows: vec![] }, &[8, 0, 0, 0, 0]);
    }
}
