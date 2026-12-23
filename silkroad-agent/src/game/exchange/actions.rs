//! Validate each native inventory offer before producing either player's
//! acknowledgement. No bags or wallets are mutated while editing terms.
use super::{Error, Exchanges, OfferedItem, Phase};
use crate::game::chest::build_item_content_data;
use bevy::prelude::Entity;
use silkroad_game_base::{Inventory, MainInventorySlot};
use silkroad_protocol::{
    exchange::{ExchangePeerItems, ExchangePeerUpdate},
    inventory::{
        InventoryItemData, InventoryOperationError as Failure, InventoryOperationRequest as Request,
        InventoryOperationResponseData as Ack, InventoryOperationResult, RentInfo,
    },
};

pub(crate) enum PeerChange {
    Update(ExchangePeerUpdate),
    Replace(ExchangePeerItems),
}

pub(crate) struct Accepted {
    pub reply: InventoryOperationResult,
    pub peer: Entity,
    pub change: PeerChange,
}

impl From<Error> for Failure {
    fn from(value: Error) -> Self {
        match value {
            Error::Unexpected | Error::Busy | Error::Duplicate => Self::Busy,
            Error::OfferFull => Self::TradeOfferFull,
            Error::MissingItem | Error::Stale => Self::TradeItemMissing,
            Error::InsufficientGold => Self::NotEnoughGold,
            Error::InventoryFull => Self::TradeInventoryFull,
            Error::BalanceOverflow | Error::Untradeable | Error::Empty | Error::InvalidParticipant => Self::CannotTrade,
        }
    }
}

fn content(inventory: &Inventory, expected: OfferedItem, trade_slot: u8) -> Result<InventoryItemData, Error> {
    let pos = MainInventorySlot::Bag(expected.slot);
    if OfferedItem::from_bag(inventory, pos.as_raw())? != expected {
        return Err(Error::Stale);
    }
    let item = inventory.get_item_at(pos).ok_or(Error::MissingItem)?;
    Ok(InventoryItemData::new(
        trade_slot,
        RentInfo::Empty,
        build_item_content_data(item),
    ))
}

impl Exchanges {
    pub(super) fn offer_request(
        &mut self,
        player: Entity,
        owner_uid: u32,
        inventory: &Inventory,
        balance: u64,
        request: &Request,
    ) -> Result<Accepted, Failure> {
        let (players, phase) = self.session(player)?;
        let Phase::Editing(terms) = phase else {
            return Err(Failure::Busy);
        };
        let side = usize::from(player == players[1]);
        let peer = players[1 - side];
        let (reply, change) = match *request {
            Request::OfferItem { inventory_slot } => {
                let offer = OfferedItem::from_bag(inventory, inventory_slot)?;
                let mut item = content(inventory, offer, 0)?;
                let trade_slot = self.add(player, offer)?;
                item.slot = trade_slot;
                (
                    Ack::OfferItem {
                        inventory_slot,
                        trade_slot,
                    },
                    PeerChange::Update(ExchangePeerUpdate::Item(item)),
                )
            },
            Request::RemoveOffer { trade_slot } => {
                // Prepare a complete replacement before modifying terms. The
                // peer must not receive the owner's private bag positions.
                let slots = &terms.offers[side].items;
                let mut rows = Vec::new();
                for (index, value) in slots.iter().enumerate() {
                    if index as u8 != trade_slot {
                        if let Some(item) = value {
                            rows.push(content(inventory, *item, index as u8)?);
                        }
                    }
                }
                self.remove(player, trade_slot)?;
                (
                    Ack::RemoveOffer { trade_slot },
                    PeerChange::Replace(ExchangePeerItems { owner: owner_uid, rows }),
                )
            },
            Request::OfferGold { amount } => {
                self.gold(player, amount, balance)?;
                (
                    Ack::OfferGold { amount },
                    PeerChange::Update(ExchangePeerUpdate::Gold { amount }),
                )
            },
            _ => return Err(Failure::CannotTrade),
        };
        Ok(Accepted {
            reply: InventoryOperationResult::Success(reply),
            peer,
            change,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::World;
    use silkroad_game_base::{ChangeTracked, Item, ItemTypeData};
    use std::time::Duration;

    fn pair() -> [Entity; 2] {
        let mut world = World::new();
        std::array::from_fn(|_| world.spawn_empty().id())
    }

    #[test]
    fn offer_needs_an_open_session_and_sufficient_balance() {
        let [a, b] = pair();
        let mut sessions = Exchanges::default();
        let bag = Inventory::new(18);
        let send = |s: &mut Exchanges, amount| s.offer_request(b, 102, &bag, 50, &Request::OfferGold { amount });
        assert!(matches!(send(&mut sessions, 1), Err(Failure::Busy)));
        sessions.invite(a, b, Duration::from_secs(20)).unwrap();
        assert!(matches!(send(&mut sessions, 1), Err(Failure::Busy)));
        sessions.answer(b, true, Duration::ZERO).unwrap();
        assert!(matches!(send(&mut sessions, 51), Err(Failure::NotEnoughGold)));
        let accepted = send(&mut sessions, 50).unwrap();
        assert_eq!(accepted.peer, a);
        assert!(matches!(
            accepted.reply,
            InventoryOperationResult::Success(Ack::OfferGold { amount: 50 })
        ));
        assert!(matches!(
            accepted.change,
            PeerChange::Update(ExchangePeerUpdate::Gold { amount: 50 })
        ));
        assert!(matches!(send(&mut sessions, 50), Err(Failure::Busy)));
        send(&mut sessions, 0).unwrap();
        assert_eq!(sessions.confirm(b), Err(Error::Empty));
        sessions.cancel(b).unwrap();
        assert!(matches!(send(&mut sessions, 5), Err(Failure::Busy)));
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_offer_mirrors_worn_gear_and_refreshes_holes_on_removal() {
        let [a, b] = pair();
        let mut sessions = Exchanges::default();
        sessions.invite(a, b, Duration::from_secs(20)).unwrap();
        sessions.answer(b, true, Duration::ZERO).unwrap();
        let items = crate::world::packed_test_items();
        let mut bag = Inventory::new(25);
        let input = |n| MainInventorySlot::from_raw(n).unwrap();
        let blade = |durability| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: items.find_id(10775).unwrap(),
            type_data: ItemTypeData::Equipment {
                upgrade_level: 3,
                durability: Some(durability),
            },
            variance: Some(528),
        };
        bag.set_item(input(19), blade(42)).unwrap();
        bag.set_item(
            input(23),
            Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: items.find_id(4).unwrap(),
                type_data: ItemTypeData::Consumable { amount: 17 },
                variance: None,
            },
        )
        .unwrap();
        let send = |s: &mut Exchanges, inventory: &Inventory, req| s.offer_request(a, 101, inventory, 500, &req);
        let add = |inventory_slot| Request::OfferItem { inventory_slot };
        let remove = |trade_slot| Request::RemoveOffer { trade_slot };
        assert!(matches!(
            send(&mut sessions, &bag, add(17)),
            Err(Failure::TradeItemMissing)
        ));
        let first = send(&mut sessions, &bag, add(23)).unwrap();
        assert_eq!(first.peer, b);
        assert!(matches!(
            first.reply,
            InventoryOperationResult::Success(Ack::OfferItem {
                inventory_slot: 23,
                trade_slot: 0
            })
        ));
        let second = send(&mut sessions, &bag, add(19)).unwrap();
        let PeerChange::Update(ExchangePeerUpdate::Item(item)) = second.change else {
            panic!("expected item")
        };
        let gear = item.content_data.equipment_data.unwrap();
        assert_eq!(
            (item.slot, gear.plus_level, gear.variance, gear.durability),
            (1, 3, 528, 42)
        );
        assert!(matches!(send(&mut sessions, &bag, add(19)), Err(Failure::Busy)));
        sessions.confirm(a).unwrap();
        bag.set_item(input(19), blade(41)).unwrap();
        assert!(matches!(
            send(&mut sessions, &bag, remove(0)),
            Err(Failure::TradeItemMissing)
        ));
        assert_eq!(sessions.confirm(a), Err(Error::Duplicate));
        bag.set_item(input(19), blade(42)).unwrap();
        let removed = send(&mut sessions, &bag, remove(0)).unwrap();
        let PeerChange::Replace(reload) = removed.change else {
            panic!("expected replacement")
        };
        assert_eq!((reload.owner, reload.rows.len(), reload.rows[0].slot), (101, 1, 1));
        sessions.confirm(a).unwrap();
        let last = send(&mut sessions, &bag, remove(1)).unwrap();
        assert!(matches!(last.change, PeerChange::Replace(items) if items.rows.is_empty()));
        assert_eq!(sessions.confirm(a), Err(Error::Empty));
        assert_eq!(bag.items().count(), 2);
        assert!(bag.changes().is_empty());
    }
}
