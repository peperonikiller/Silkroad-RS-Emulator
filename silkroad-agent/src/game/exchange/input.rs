//! Classify exchange commands before splitting ordinary inputs by opcode.
//! In particular 7034 edits, confirmation and cancellation must retain their
//! relative order within one tick. Leave 3080 to the shared prompt router.
use super::control::Command;
use silkroad_protocol::{
    exchange::{ExchangeApprove, ExchangeCancel, ExchangeConfirm, ExchangeInvite},
    inventory::{InventoryOperation, InventoryOperationRequest as Op},
};
use skrillax_packet::Packet;
use skrillax_stream::stream::DynamicPacket;

pub(crate) fn classify(packet: DynamicPacket) -> Result<Command, DynamicPacket> {
    match packet.opcode() {
        ExchangeInvite::ID => Ok(Command::Invite(packet.into_packet::<ExchangeInvite>()?.target)),
        ExchangeConfirm::ID => packet.into_packet::<ExchangeConfirm>().map(|_| Command::Confirm),
        ExchangeApprove::ID => packet.into_packet::<ExchangeApprove>().map(|_| Command::Approve),
        ExchangeCancel::ID => packet.into_packet::<ExchangeCancel>().map(|_| Command::Cancel),
        InventoryOperation::ID => {
            let inventory = packet.into_packet::<InventoryOperation>()?;
            match inventory.data {
                Op::OfferItem { .. } | Op::RemoveOffer { .. } | Op::OfferGold { .. } => {
                    Ok(Command::Offer(inventory.data))
                },
                _ => Err(inventory.into()),
            }
        },
        _ => Err(packet),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_protocol::party::InvitationAnswer;

    #[test]
    fn original_order_and_unrelated_inputs_are_preserved() {
        let inventory = |data| InventoryOperation { data }.into();
        let packets: Vec<DynamicPacket> = vec![
            ExchangeInvite { target: 49 }.into(),
            inventory(Op::OfferItem { inventory_slot: 23 }),
            ExchangeConfirm.into(),
            inventory(Op::RemoveOffer { trade_slot: 2 }),
            inventory(Op::OfferGold { amount: 101 }),
            ExchangeApprove.into(),
            ExchangeCancel.into(),
        ];
        let commands: Vec<_> = packets.into_iter().map(|p| classify(p).ok().unwrap()).collect();
        assert!(matches!(
            commands.as_slice(),
            [
                Command::Invite(49),
                Command::Offer(Op::OfferItem { inventory_slot: 23 }),
                Command::Confirm,
                Command::Offer(Op::RemoveOffer { trade_slot: 2 }),
                Command::Offer(Op::OfferGold { amount: 101 }),
                Command::Approve,
                Command::Cancel,
            ]
        ));
        let ordinary = classify(inventory(Op::Move {
            source: 21,
            target: 22,
            amount: 3,
        }))
        .err()
        .unwrap();
        assert!(matches!(
            ordinary.into_packet::<InventoryOperation>().ok().unwrap().data,
            Op::Move {
                source: 21,
                target: 22,
                amount: 3
            }
        ));
        let answer = classify(InvitationAnswer::Accept { answer: 1 }.into()).err().unwrap();
        assert!(matches!(
            answer.into_packet::<InvitationAnswer>().ok(),
            Some(InvitationAnswer::Accept { answer: 1 })
        ));
    }
}
