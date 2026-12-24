//! Prepare both inventories on disposable copies. The commit stage alone may
//! expose the new balances and bags to gameplay.
pub(in crate::game) mod storage;
pub(in crate::game) use storage::CommitError;

use super::{Error, OfferedItem, Settlement};
use bevy::prelude::Entity;
use silkroad_definitions::TypeId;
use silkroad_game_base::{BagSlot, ChangeTracked, Inventory, Item, ItemTypeData, MainInventorySlot};

pub(crate) struct Participant<'a> {
    pub entity: Entity,
    pub account: i32,
    pub character: i32,
    pub gold: u64,
    pub inventory: &'a Inventory,
}

/// What a transaction expects to find before it changes anything.
pub(in crate::game) struct Snapshot {
    account: i32,
    character: i32,
    gold: i64,
    bag: Vec<OfferedItem>,
}

#[derive(Debug, PartialEq, Eq)]
struct Transfer {
    sender: usize,
    from: u8,
    to: u8,
}

pub(crate) struct Plan {
    before: [Snapshot; 2],
    transfers: Vec<Transfer>,
    after: [Outcome; 2],
}

pub(crate) struct Outcome {
    pub gold: u64,
    pub inventory: Inventory,
}

impl OfferedItem {
    fn snapshot(slot: BagSlot, item: &Item) -> Self {
        Self {
            slot,
            reference: item.reference.common.ref_id,
            data: item.type_data,
            magic: item.magic,
            advanced: item.advanced,
            sockets: item.sockets,
            variance: item.variance,
        }
    }

    pub(crate) fn from_bag(inventory: &Inventory, raw: u8) -> Result<Self, Error> {
        let location = inventory.slot_from_raw(raw).map_err(|_| Error::MissingItem)?;
        let MainInventorySlot::Bag(slot) = location else {
            return Err(Error::Untradeable);
        };
        let item = inventory.get_item_at(location).ok_or(Error::MissingItem)?;
        let reference = item.reference;
        // Fail closed for cash, quest, pet, job and other special objects.
        // The exact scope of the individual PK2 mask bits is still unknown.
        let allowed = match (reference.common.type_id, item.type_data) {
            (TypeId(3, 1, 1..=6, _), ItemTypeData::Equipment { .. }) => {
                reference.max_stack_size == 1
                    && (reference.common.id.starts_with("ITEM_CH_") || reference.common.id.starts_with("ITEM_EU_"))
            },
            (TypeId(3, 3, 1..=4, _), ItemTypeData::Consumable { amount }) => {
                reference.common.id.starts_with("ITEM_ETC_") && amount > 0 && amount <= reference.max_stack_size
            },
            _ => false,
        };
        // A used pet scroll owns the pet's bag and stays with its character.
        if item.locked || crate::game::companions::is_used_scroll(item) || !reference.common.service || !reference.standard_exchange_flags || !allowed {
            return Err(Error::Untradeable);
        }
        Ok(Self::snapshot(slot, item))
    }

    pub(in crate::game) fn raw(&self) -> u8 {
        MainInventorySlot::Bag(self.slot).as_raw()
    }
}

impl Participant<'_> {
    pub(in crate::game) fn snapshot(&self) -> Result<Snapshot, Error> {
        let mut bag: Vec<_> = self
            .inventory
            .items()
            .filter_map(|(pos, item)| {
                let MainInventorySlot::Bag(slot) = pos else { return None };
                Some(OfferedItem::snapshot(slot, item))
            })
            .collect();
        bag.sort_by_key(|row| row.slot);
        Ok(Snapshot {
            account: self.account,
            character: self.character,
            gold: i64::try_from(self.gold).map_err(|_| Error::BalanceOverflow)?,
            bag,
        })
    }
}

impl Settlement {
    pub(crate) fn prepare(&self, sides: [Participant<'_>; 2]) -> Result<Plan, Error> {
        if self.players[0] == self.players[1]
            || sides[0].account == sides[1].account
            || sides[0].character == sides[1].character
            || sides
                .iter()
                .zip(self.players)
                .any(|(p, expected)| p.entity != expected || p.account <= 0 || p.character <= 0)
        {
            return Err(Error::InvalidParticipant);
        }
        let before = [sides[0].snapshot()?, sides[1].snapshot()?];
        let mut after = sides.each_ref().map(|p| Outcome {
            gold: p.gold,
            inventory: p.inventory.preview(),
        });
        let mut transfers = Vec::new();
        for src in 0..2 {
            let dst = 1 - src;
            let debit = self.offers[src].gold;
            let credit = self.offers[dst].gold;
            after[src].gold = sides[src]
                .gold
                .checked_sub(debit)
                .ok_or(Error::InsufficientGold)?
                .checked_add(credit)
                .filter(|&v| v <= i64::MAX as u64)
                .ok_or(Error::BalanceOverflow)?;
            // 00DC9C50 inserts incoming rows in trade-slot order before
            // processing the local player's outgoing rows. No auto-stacking.
            for offer in self.offers[src].items.iter().flatten() {
                let input = sides[src].inventory;
                if OfferedItem::from_bag(input, offer.raw())? != *offer {
                    return Err(Error::Stale);
                }
                let item = input
                    .get_item_at(MainInventorySlot::Bag(offer.slot))
                    .ok_or(Error::MissingItem)?;
                let target = after[dst].inventory.empty_slot().ok_or(Error::InventoryFull)?;
                after[dst]
                    .inventory
                    .set_item(target, *item)
                    .map_err(|_| Error::InventoryFull)?;
                transfers.push(Transfer {
                    sender: src,
                    from: offer.raw(),
                    to: target.as_raw(),
                });
            }
        }
        if transfers.is_empty() && self.offers[0].gold == self.offers[1].gold {
            return Err(Error::Empty);
        }
        for movement in &transfers {
            let inventory = &mut after[movement.sender].inventory;
            let source = inventory.slot_from_raw(movement.from).map_err(|_| Error::MissingItem)?;
            inventory.remove_from_slot(source).ok_or(Error::Duplicate)?;
        }
        // The database transaction owns the transfer. Never enqueue a second
        // copy of the removes through ordinary inventory change tracking.
        for outcome in &mut after {
            outcome.inventory.changes();
        }
        Ok(Plan {
            before,
            transfers,
            after,
        })
    }
}

#[cfg(test)]
mod tests {
    mod database;
    use super::*;
    use crate::game::exchange::Exchanges;
    use bevy::prelude::World;
    use std::time::Duration;

    fn pair() -> [Entity; 2] {
        let mut world = World::new();
        std::array::from_fn(|_| world.spawn_empty().id())
    }

    fn parties<'a>(ids: [Entity; 2], bags: &'a [Inventory; 2], gold: [u64; 2]) -> [Participant<'a>; 2] {
        std::array::from_fn(|i| Participant {
            entity: ids[i],
            account: [101, 102][i],
            character: [22, 11][i],
            gold: gold[i],
            inventory: &bags[i],
        })
    }

    fn start([a, b]: [Entity; 2]) -> Exchanges {
        let mut sessions = Exchanges::default();
        sessions.invite(a, b, Duration::from_secs(10)).unwrap();
        assert_eq!(sessions.answer(b, true, Duration::ZERO), Ok(true));
        sessions
    }

    fn sign(sessions: &mut Exchanges, [a, b]: [Entity; 2]) -> Settlement {
        sessions.confirm(a).unwrap();
        sessions.confirm(b).unwrap();
        assert!(sessions.approve(b).unwrap().is_none());
        sessions.approve(a).unwrap().unwrap()
    }

    fn slot(n: u8) -> MainInventorySlot {
        MainInventorySlot::from_raw(n).unwrap()
    }

    fn put(bag: &mut Inventory, position: u8, reference: u32, data: ItemTypeData, variance: Option<u64>) {
        let reference = crate::world::packed_test_items().find_id(reference).unwrap();
        bag.set_item(
            slot(position),
            Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3], locked: false,
                reference,
                type_data: data,
                variance,
            },
        )
        .unwrap();
    }

    fn gear(wear: u32) -> ItemTypeData {
        ItemTypeData::Equipment {
            upgrade_level: 3,
            durability: Some(wear),
        }
    }

    fn stack(amount: u16) -> ItemTypeData {
        ItemTypeData::Consumable { amount }
    }

    #[test]
    fn wallets_are_rechecked_without_saturation_or_borrowing_from_incoming_gold() {
        let ids = pair();
        let mut sessions = start(ids);
        let bags = [Inventory::new(18), Inventory::new(18)];
        sessions.gold(ids[0], 70, 70).unwrap();
        sessions.gold(ids[1], 90, 100).unwrap();
        let ticket = sign(&mut sessions, ids);
        let plan = |gold| ticket.prepare(parties(ids, &bags, gold));
        assert!(matches!(plan([69, 100]), Err(Error::InsufficientGold)));
        assert!(matches!(plan([i64::MAX as u64, 100]), Err(Error::BalanceOverflow)));
        assert!(matches!(plan([70, u64::MAX]), Err(Error::BalanceOverflow)));
        let mut reversed = parties(ids, &bags, [70, 100]);
        reversed.swap(0, 1);
        assert!(matches!(ticket.prepare(reversed), Err(Error::InvalidParticipant)));
        let mut same_account = parties(ids, &bags, [70, 100]);
        same_account[1].account = same_account[0].account;
        assert!(matches!(ticket.prepare(same_account), Err(Error::InvalidParticipant)));
        assert_eq!(plan([70, 100]).unwrap().after.map(|p| p.gold), [90, 80]);
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_exchange_rejects_restricted_stale_and_full_bags() {
        let ids = pair();
        let mut sessions = start(ids);
        let mut bags = [Inventory::new(20), Inventory::new(18)];
        put(&mut bags[0], 6, 10775, gear(42), Some(528));
        assert!(matches!(OfferedItem::from_bag(&bags[0], 6), Err(Error::Untradeable)));
        assert!(matches!(OfferedItem::from_bag(&bags[0], 255), Err(Error::MissingItem)));
        for (id, kind) in [
            (5914, stack(1)),
            (3632, gear(10)),
            (3655, stack(10)),
            (39008, stack(1)),
            (4, stack(0)),
            (4, stack(51)),
        ] {
            put(&mut bags[0], 17, id, kind, None);
            assert!(
                matches!(OfferedItem::from_bag(&bags[0], 17), Err(Error::Untradeable)),
                "item {id}"
            );
        }
        put(&mut bags[0], 17, 10775, gear(42), Some(528));
        put(&mut bags[1], 17, 4, stack(17), None);
        for i in 0..2 {
            sessions
                .add(ids[i], OfferedItem::from_bag(&bags[i], 17).unwrap())
                .unwrap();
        }
        let ticket = sign(&mut sessions, ids);
        let check = |bags: &[Inventory; 2]| ticket.prepare(parties(ids, bags, [50, 100]));
        assert!(matches!(check(&bags), Err(Error::InventoryFull)));
        bags[1].expand_bag(1).unwrap();
        put(&mut bags[1], 17, 4, stack(16), None);
        assert!(matches!(check(&bags), Err(Error::Stale)));
        put(&mut bags[1], 17, 4, stack(17), None);
        for (kind, variance) in [
            (gear(41), 528),
            (gear(42), 530),
            (
                ItemTypeData::Equipment {
                    upgrade_level: 4,
                    durability: Some(42),
                },
                528,
            ),
        ] {
            put(&mut bags[0], 17, 10775, kind, Some(variance));
            assert!(matches!(check(&bags), Err(Error::Stale)));
        }
        assert_eq!(bags[1].get_item_at(slot(17)).unwrap().stack_size(), 17);
        assert!(bags[0].changes().is_empty() && bags[1].changes().is_empty());
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_placement_uses_peer_order_before_removal_without_autostacking() {
        let ids = pair();
        let mut sessions = start(ids);
        let mut bags = [Inventory::new(21), Inventory::new(21)];
        put(&mut bags[0], 17, 4, stack(17), None);
        put(&mut bags[0], 19, 10775, gear(42), Some(528));
        put(&mut bags[1], 17, 62, stack(80), None);
        put(&mut bags[1], 19, 4, stack(3), None);
        for (i, n) in [(0, 19), (0, 17), (1, 17)] {
            sessions
                .add(ids[i], OfferedItem::from_bag(&bags[i], n).unwrap())
                .unwrap();
        }
        let ticket = sign(&mut sessions, ids);
        let mut plan = ticket.prepare(parties(ids, &bags, [200, 100])).unwrap();
        assert_eq!(
            plan.transfers,
            [
                Transfer {
                    sender: 0,
                    from: 19,
                    to: 18
                },
                Transfer {
                    sender: 0,
                    from: 17,
                    to: 20
                },
                Transfer {
                    sender: 1,
                    from: 17,
                    to: 18
                },
            ]
        );
        let b = &plan.after[1].inventory;
        let weapon = b.get_item_at(slot(18)).unwrap();
        assert_eq!(
            (weapon.variance, weapon.upgrade_level(), weapon.durability()),
            (Some(528), 3, 42)
        );
        assert_eq!(b.get_item_at(slot(19)).unwrap().stack_size(), 3);
        assert_eq!(b.get_item_at(slot(20)).unwrap().stack_size(), 17);
        assert!(b.get_item_at(slot(17)).is_none());
        assert_eq!(plan.after[0].inventory.get_item_at(slot(18)).unwrap().stack_size(), 80);
        assert!(plan.after.iter_mut().all(|p| p.inventory.changes().is_empty()));
        assert!(bags[0].get_item_at(slot(19)).is_some());
    }
}
