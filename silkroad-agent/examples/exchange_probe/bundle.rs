//! Multi-stack and gold-only scenarios. Each step starts from fresh logins.
//! Never merge two potion stacks or rely on the order of the SQL rows.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Step {
    Send,
    Return,
    Refund,
    Check,
}

// Source on East and expected destination on West, in final trade-cell order.
// Slot 2 is reused after a removal. Slot 7 stays empty through completion.
const MOVES: [(u8, u8); 11] = [
    (31, 17),
    (20, 20),
    (19, 21),
    (22, 22),
    (23, 23),
    (24, 24),
    (25, 25),
    (27, 26),
    (28, 27),
    (21, 28),
    (30, 29),
];

fn potion(item: &InventoryItemData, slot: u8, origin: u8) {
    assert_eq!((item.slot, item.content_data.res_id), (slot, 4));
    assert_eq!(
        item.content_data.expendable_data.as_ref().unwrap().stack_size,
        u16::from(origin - 17)
    );
}

impl Step {
    pub(super) fn parse(mode: &str) -> Option<Self> {
        match mode {
            "bundle" => Some(Self::Send),
            "bundle-back" => Some(Self::Return),
            "bundle-refund" => Some(Self::Refund),
            "verify-bundle" => Some(Self::Check),
            _ => None,
        }
    }

    pub(super) fn check(self, east: bool, items: &[InventoryItemData], gold: u64) {
        let paid = matches!(self, Self::Return | Self::Refund);
        let expected = match (east, paid) {
            (true, false) => 425,
            (false, false) => 225,
            (true, true) => 502,
            (false, true) => 148,
        };
        assert_eq!(gold, expected);
        let mut count = 2;
        for origin in 19..=31 {
            let dest = MOVES.iter().find(|(src, _)| *src == origin).map(|(_, dst)| *dst);
            let moved = self == Self::Return && dest.is_some();
            if east != moved {
                let at = if moved { dest.unwrap() } else { origin };
                potion(items.iter().find(|item| item.slot == at).unwrap(), at, origin);
                count += 1;
            }
        }
        assert_eq!(items.len(), count);
    }

    pub(super) async fn run(self, east: &mut Peer, west: &mut Peer) -> TestResult<()> {
        if self == Self::Check {
            return Ok(());
        }
        start(east, west, 1).await?;
        match self {
            Self::Send => {
                let mut slots = [31, 20, 29, 22, 23, 24, 25, 26, 27, 28, 21, 30];
                for (key, &src) in slots.iter().enumerate() {
                    add(east, west, src, key as u8, src).await?;
                }
                let data = Op::OfferItem { inventory_slot: 19 };
                east.writer.write_packet(InventoryOperation { data }).await?;
                assert!(matches!(
                    receive(&mut east.reader).await,
                    ResultPacket::Failure(InventoryOperationError::TradeOfferFull)
                ));
                remove(east, west, 2, &slots).await?;
                add(east, west, 19, 2, 19).await?;
                slots[2] = 19;
                remove(east, west, 7, &slots).await?;
                edit(west, east, Op::OfferGold { amount: 77 }).await?;
                println!("PASS 12 offers, capacity rejection, hole reuse and sparse peer refresh");
            },
            Self::Return => {
                let mut reverse = MOVES;
                reverse.sort_by_key(|&(src, _)| src);
                for (key, &(origin, from)) in reverse.iter().enumerate() {
                    add(west, east, from, key as u8, origin).await?;
                }
            },
            Self::Refund => edit(east, west, Op::OfferGold { amount: 77 }).await?,
            Self::Check => unreachable!(),
        }
        confirm(east, west).await?;
        confirm(west, east).await?;
        approve(west, true).await?;
        approve(east, true).await?;
        for side in [east, west] {
            let _: ExchangeCompleted = receive(&mut side.reader).await;
        }
        println!("PASS both completion packets, check next step on reconnect");
        Ok(())
    }
}

async fn add(a: &mut Peer, b: &mut Peer, src: u8, key: u8, origin: u8) -> TestResult<()> {
    let data = Op::OfferItem { inventory_slot: src };
    a.writer.write_packet(InventoryOperation { data }).await?;
    assert!(matches!(receive(&mut a.reader).await,
        ResultPacket::Success(Ack::OfferItem { inventory_slot, trade_slot })
        if (inventory_slot, trade_slot) == (src, key)));
    let ExchangeSnapshot::Local(own) = receive(&mut a.reader).await else {
        panic!("missing local offer")
    };
    assert_eq!(own.owner, a.uid);
    let added = own.rows.iter().find(|r| r.inventory_slot == src).unwrap();
    potion(&added.item, key, origin);
    let ExchangePeerUpdate::Item(row) = receive(&mut b.reader).await else {
        panic!("missing peer item")
    };
    potion(&row, key, origin);
    Ok(())
}

async fn remove(a: &mut Peer, b: &mut Peer, key: u8, slots: &[u8]) -> TestResult<()> {
    let data = Op::RemoveOffer { trade_slot: key };
    a.writer.write_packet(InventoryOperation { data }).await?;
    assert!(matches!(receive(&mut a.reader).await,
        ResultPacket::Success(Ack::RemoveOffer { trade_slot }) if trade_slot == key));
    let ExchangeSnapshot::Local(own) = receive(&mut a.reader).await else {
        panic!("missing local offer")
    };
    assert_eq!(own.owner, a.uid);
    assert_eq!(own.rows.len(), slots.len() - 1);
    assert!(own.rows.iter().all(|row| row.item.slot != key));
    let ExchangeSnapshot::Peer(list) = receive(&mut b.reader).await else {
        panic!("missing peer offer")
    };
    assert_eq!(list.owner, a.uid);
    assert_eq!(list.rows.len(), slots.len() - 1);
    let kept = slots.iter().enumerate().filter(|(k, _)| *k != usize::from(key));
    for (row, (k, &origin)) in list.rows.iter().zip(kept) {
        potion(row, k as u8, origin);
    }
    Ok(())
}
