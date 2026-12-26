//! Two-party exchange state. Network activation is separate from session validation.
mod actions;
mod control;
mod input;
mod settlement;
mod world;

// Stalls and the consignment market move items and gold the same way.
pub(super) use settlement::{storage, CommitError, Outcome, Participant, Snapshot};

#[cfg(feature = "player-exchange")]
pub(crate) use input::classify;

#[cfg(feature = "player-exchange")]
pub(super) fn install(app: &mut bevy::prelude::App) {
    use bevy::prelude::{IntoScheduleConfigs, PreUpdate};
    app.init_resource::<world::Pending>()
        .add_message::<crate::input::PlayerInputEvent<control::Command>>()
        .add_systems(PreUpdate, (world::reconcile, world::route).chain().after(super::prompts::route));
}

use bevy::prelude::{Entity, Resource};
use silkroad_game_base::{BagSlot, ItemTypeData};
use silkroad_protocol::exchange::OFFER_SLOTS;
use std::{collections::HashMap, time::Duration};

/// Compare the entire snapshot again at settlement. The persistent item ID
/// must be preserved by moving the original database row, never minting a copy.
#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) struct OfferedItem {
    pub slot: BagSlot,
    pub reference: u32,
    pub magic: [u64; 11],
    pub advanced: u8,
    pub sockets: [i64; 3],
    pub variance: Option<u64>,
    pub data: ItemTypeData,
}

#[derive(Default)]
pub(super) struct Offer {
    pub items: [Option<OfferedItem>; OFFER_SLOTS],
    pub gold: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Busy,
    Unexpected,
    Duplicate,
    OfferFull,
    MissingItem,
    InsufficientGold,
    BalanceOverflow,
    InvalidParticipant,
    InventoryFull,
    Untradeable,
    Stale,
    Empty,
}

#[derive(Default)]
struct Terms {
    offers: [Offer; 2],
    confirmed: [bool; 2],
    approved: [bool; 2],
}

enum Phase {
    Pending(Duration),
    Editing(Box<Terms>),
    Settling,
}

struct Session {
    peer: Entity,
    phase: Phase,
}

/// An owned, single-use handoff. Neither party may start another exchange
/// until persistence reports an outcome, even if a connection drops.
pub(super) struct Settlement {
    pub players: [Entity; 2],
    pub offers: [Offer; 2],
}

#[derive(Resource, Default)]
pub(crate) struct Exchanges {
    owner: HashMap<Entity, Entity>,
    sessions: HashMap<Entity, Session>,
}

impl Exchanges {
    pub(crate) fn busy(&self, player: Entity) -> bool {
        self.owner.contains_key(&player)
    }

    pub(crate) fn holds_inventory(&self, player: Entity) -> bool {
        self.owner.get(&player).and_then(|key| self.sessions.get(key))
            .is_some_and(|s| !matches!(s.phase, Phase::Pending(_)))
    }

    pub(crate) fn has_prompt(&self, player: Entity) -> bool {
        self.owner.get(&player).and_then(|key| self.sessions.get(key)).is_some_and(|session| {
            session.peer == player && matches!(session.phase, Phase::Pending(_))
        })
    }

    // Distance, invitation preferences and competing prompt checks belong to
    // the world handler, before this reservation.
    pub(super) fn invite(&mut self, from: Entity, to: Entity, deadline: Duration) -> Result<(), Error> {
        if from == to || self.owner.contains_key(&from) || self.owner.contains_key(&to) {
            return Err(Error::Busy);
        }
        self.owner.insert(from, from);
        self.owner.insert(to, from);
        self.sessions.insert(
            from,
            Session {
                peer: to,
                phase: Phase::Pending(deadline),
            },
        );
        Ok(())
    }

    fn session(&mut self, player: Entity) -> Result<([Entity; 2], &mut Phase), Error> {
        let from = *self.owner.get(&player).ok_or(Error::Unexpected)?;
        let session = self.sessions.get_mut(&from).ok_or(Error::Unexpected)?;
        Ok(([from, session.peer], &mut session.phase))
    }

    fn release(&mut self, players: [Entity; 2]) {
        self.sessions.remove(&players[0]);
        for player in players {
            self.owner.remove(&player);
        }
    }

    pub(super) fn answer(&mut self, target: Entity, accept: bool, now: Duration) -> Result<bool, Error> {
        let (players, phase) = self.session(target)?;
        let Phase::Pending(deadline) = phase else {
            return Err(Error::Unexpected);
        };
        if target != players[1] {
            return Err(Error::Unexpected);
        }
        if !accept || now >= *deadline {
            self.release(players);
            return Ok(false);
        }
        *phase = Phase::Editing(Box::default());
        Ok(true)
    }

    pub(super) fn expire(&mut self, now: Duration) -> Vec<[Entity; 2]> {
        let expired: Vec<_> = self
            .sessions
            .iter()
            .filter_map(|(&from, s)| {
                matches!(s.phase, Phase::Pending(deadline) if now >= deadline).then_some([from, s.peer])
            })
            .collect();
        for &players in &expired {
            self.release(players);
        }
        expired
    }

    pub(super) fn cancel(&mut self, player: Entity) -> Result<[Entity; 2], Error> {
        let (players, phase) = self.session(player)?;
        if matches!(phase, Phase::Settling) {
            return Err(Error::Busy);
        }
        self.release(players);
        Ok(players)
    }

    fn edit<T>(&mut self, player: Entity, apply: impl FnOnce(&mut Offer) -> Result<T, Error>) -> Result<T, Error> {
        let (players, phase) = self.session(player)?;
        let Phase::Editing(terms) = phase else {
            return Err(Error::Unexpected);
        };
        let result = apply(&mut terms.offers[usize::from(player == players[1])])?;
        terms.confirmed = [false; 2];
        terms.approved = [false; 2];
        Ok(result)
    }

    pub(super) fn add(&mut self, player: Entity, item: OfferedItem) -> Result<u8, Error> {
        self.edit(player, |offer| {
            if offer.items.iter().flatten().any(|i| i.slot == item.slot) {
                return Err(Error::Duplicate);
            }
            let pos = offer.items.iter().position(Option::is_none).ok_or(Error::OfferFull)?;
            offer.items[pos] = Some(item);
            Ok(pos as u8)
        })
    }

    pub(super) fn remove(&mut self, player: Entity, pos: u8) -> Result<OfferedItem, Error> {
        self.edit(player, |offer| {
            offer
                .items
                .get_mut(usize::from(pos))
                .and_then(Option::take)
                .ok_or(Error::MissingItem)
        })
    }

    pub(super) fn gold(&mut self, player: Entity, value: u64, balance: u64) -> Result<(), Error> {
        self.edit(player, |offer| {
            if value > balance {
                return Err(Error::InsufficientGold);
            }
            if value == offer.gold {
                return Err(Error::Duplicate);
            }
            offer.gold = value;
            Ok(())
        })
    }

    pub(super) fn confirm(&mut self, player: Entity) -> Result<(), Error> {
        let (players, phase) = self.session(player)?;
        let Phase::Editing(terms) = phase else {
            return Err(Error::Unexpected);
        };
        if terms
            .offers
            .iter()
            .all(|o| o.gold == 0 && o.items.iter().all(Option::is_none))
        {
            return Err(Error::Empty);
        }
        let flag = &mut terms.confirmed[usize::from(player == players[1])];
        if *flag {
            return Err(Error::Duplicate);
        }
        *flag = true;
        Ok(())
    }

    pub(super) fn approve(&mut self, player: Entity) -> Result<Option<Settlement>, Error> {
        let (players, phase) = self.session(player)?;
        let Phase::Editing(terms) = phase else {
            return Err(Error::Unexpected);
        };
        if terms.confirmed != [true; 2] {
            return Err(Error::Unexpected);
        }
        let flag = &mut terms.approved[usize::from(player == players[1])];
        if *flag {
            return Err(Error::Duplicate);
        }
        *flag = true;
        if terms.approved != [true; 2] {
            return Ok(None);
        }
        let offers = std::mem::take(&mut terms.offers);
        *phase = Phase::Settling;
        Ok(Some(Settlement { players, offers }))
    }

    pub(super) fn finish(&mut self, settlement: Settlement) {
        self.release(settlement.players);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::World;

    fn players() -> [Entity; 3] {
        let mut world = World::new();
        std::array::from_fn(|_| world.spawn_empty().id())
    }

    fn item(index: u8) -> OfferedItem {
        OfferedItem {
            slot: BagSlot::new(index).unwrap(),
            reference: 10775,
            magic: [0; 11], advanced: 0, sockets: [-1; 3],
            variance: Some(528),
            data: ItemTypeData::Equipment {
                upgrade_level: 3,
                durability: Some(42),
            },
        }
    }

    const END: Duration = Duration::from_secs(10);

    #[test]
    fn invitation_is_exclusive_until_decline_expiry_or_disconnect() {
        let [a, b, c] = players();
        let mut x = Exchanges::default();
        assert_eq!(x.invite(a, a, END), Err(Error::Busy));
        x.invite(a, b, END).unwrap();
        assert_eq!(x.invite(c, b, END), Err(Error::Busy));
        assert_eq!(x.invite(b, a, END), Err(Error::Busy));
        assert_eq!(x.answer(a, true, Duration::ZERO), Err(Error::Unexpected));
        assert_eq!(x.answer(b, false, Duration::ZERO), Ok(false));
        x.invite(c, b, END).unwrap();
        assert_eq!(x.expire(END), vec![[c, b]]);
        x.invite(a, b, END).unwrap();
        assert_eq!(x.answer(b, true, END), Ok(false));
        x.invite(a, b, END).unwrap();
        assert_eq!(x.answer(b, true, Duration::ZERO), Ok(true));
        x.add(a, item(0)).unwrap();
        x.confirm(a).unwrap();
        assert_eq!(x.cancel(b), Ok([a, b]));
        assert_eq!(x.cancel(a), Err(Error::Unexpected));
        x.invite(b, a, END).unwrap();
    }

    #[test]
    fn a_changed_offer_resets_both_stages_and_handoff_is_once_only() {
        let [a, b, c] = players();
        let mut x = Exchanges::default();
        x.invite(a, b, END).unwrap();
        x.answer(b, true, Duration::ZERO).unwrap();
        assert_eq!(x.confirm(a), Err(Error::Empty));
        for i in 0..12 {
            assert_eq!(x.add(a, item(i)), Ok(i));
        }
        assert_eq!(x.add(a, item(12)), Err(Error::OfferFull));
        assert!(x.remove(a, 12).is_err());
        assert!(x.remove(a, 3).unwrap() == item(3));
        assert_eq!(x.add(a, item(12)), Ok(3));
        x.gold(b, 50, 100).unwrap();
        x.confirm(a).unwrap();
        assert_eq!(x.confirm(a), Err(Error::Duplicate));
        assert!(x.approve(a).is_err());
        x.confirm(b).unwrap();
        assert!(x.approve(a).unwrap().is_none());
        x.gold(b, 51, 100).unwrap();
        assert!(x.approve(b).is_err());
        x.confirm(b).unwrap();
        assert!(x.approve(b).is_err());
        x.confirm(a).unwrap();
        assert_eq!(x.gold(b, 101, 100), Err(Error::InsufficientGold));
        assert_eq!(x.add(a, item(12)), Err(Error::Duplicate));
        assert!(x.approve(b).unwrap().is_none());
        assert!(matches!(x.approve(b), Err(Error::Duplicate)));
        let ticket = x.approve(a).unwrap().unwrap();
        assert_eq!(ticket.players, [a, b]);
        assert_eq!(ticket.offers[1].gold, 51);
        assert!(ticket.offers[0].items[3] == Some(item(12)));
        assert!(x.approve(a).is_err());
        assert_eq!(x.cancel(b), Err(Error::Busy));
        assert_eq!(x.invite(c, a, END), Err(Error::Busy));
        x.finish(ticket);
        x.invite(c, a, END).unwrap();
    }
}
