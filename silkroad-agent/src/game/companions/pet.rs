use super::{is_companion_scroll, is_trade_goods, pet_id, unix_now};
use bevy::prelude::Component;
use rand::RngExt;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::DataEntry;
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::{Item, ItemTypeData};
use silkroad_protocol::companions::PET_BAG_PAGE;
use silkroad_protocol::inventory::{InventoryOperationError as Error, PetScrollRecord, PetScrollState};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The pet window has five pages. Transports have up to 177 slots in the data.
const MAX_PET_BAG: u32 = PET_BAG_PAGE as u32 * 5;
const MAX_CARGO: u32 = 250;
/// Above are the numbers of called transports.
pub(super) const NEW_IDS: std::ops::Range<u64> = 1..super::store::CALLED_BASE as u64;

/// The client divides by this to show the hunger of an attack pet (00885220).
pub(super) const FULL_HUNGER: u32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Pickup,
    Transport,
    Attack,
    Fellow,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Pickup, Self::Transport, Self::Attack, Self::Fellow];

    /// Has health that lasts, and can fight.
    pub fn fights(self) -> bool {
        matches!(self, Self::Attack | Self::Fellow)
    }

    pub fn of_model(model: &RefCharacterData) -> Option<Self> {
        match model.common.type_id {
            TypeId(1, 2, 3, 2) => Some(Self::Transport),
            TypeId(1, 2, 3, 3) => Some(Self::Attack),
            TypeId(1, 2, 3, 4) => Some(Self::Pickup),
            TypeId(1, 2, 3, 9) => Some(Self::Fellow),
            _ => None,
        }
    }

    pub fn of_scroll(reference: &RefItemData) -> Option<Self> {
        match reference.common.type_id {
            TypeId(3, 2, 1, 1) => Some(Self::Attack),
            TypeId(3, 2, 1, 2) => Some(Self::Pickup),
            TypeId(3, 2, 1, 3) => Some(Self::Fellow),
            TypeId(3, 2, 1, 4) => Some(Self::Transport),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(super) struct PetBag {
    size: u8,
    items: BTreeMap<u8, Item>,
    touched: BTreeSet<u8>,
}

impl PetBag {
    pub fn new(size: u8) -> Self {
        Self { size, items: BTreeMap::new(), touched: BTreeSet::new() }
    }

    pub fn size(&self) -> u8 {
        self.size
    }

    pub fn items(&self) -> impl Iterator<Item = (u8, &Item)> {
        self.items.iter().map(|(&slot, item)| (slot, item))
    }

    pub fn get(&self, slot: u8) -> Option<&Item> {
        self.items.get(&slot)
    }

    /// Load a stored item without marking it as changed.
    pub fn restore(&mut self, slot: u8, item: Item) -> bool {
        slot < self.size && self.items.insert(slot, item).is_none()
    }

    pub fn set(&mut self, slot: u8, item: Option<Item>) {
        debug_assert!(slot < self.size);
        self.touched.insert(slot);
        match item {
            Some(item) => self.items.insert(slot, item),
            None => self.items.remove(&slot),
        };
    }

    /// The present content of every slot changed since the last call.
    pub fn take_changes(&mut self) -> Vec<(u8, Option<Item>)> {
        std::mem::take(&mut self.touched)
            .into_iter()
            .map(|slot| (slot, self.items.get(&slot).copied()))
            .collect()
    }

    pub fn move_item(&mut self, from: u8, to: u8, amount: u16) -> Result<(), Error> {
        if from == to || from >= self.size || to >= self.size {
            return Err(Error::InvalidTarget);
        }
        let source = *self.get(from).ok_or(Error::InvalidTarget)?;
        let (left, placed) = transfer(source, self.get(to).copied(), amount)?;
        self.set(from, left);
        self.set(to, Some(placed));
        Ok(())
    }

    /// Fill matching stacks first, then empty slots. Either the whole item
    /// fits or nothing changes. Returns the final content of each slot.
    pub fn add(&mut self, item: Item) -> Option<Vec<(u8, Item)>> {
        if crate::game::loot::is_bound_reward(&item) {
            return None;
        }
        let max = item.reference.max_stack_size.max(1);
        let mut left = item.stack_size();
        let mut changes = Vec::new();
        if let ItemTypeData::Consumable { .. } = item.type_data {
            for (slot, held) in self.items() {
                let room = max.saturating_sub(held.stack_size()).min(left);
                if left == 0 || room == 0 || !held.same_stack_kind(&item) {
                    continue;
                }
                changes.push((slot, with_count(*held, held.stack_size() + room)));
                left -= room;
            }
        }
        for slot in (0..self.size).filter(|slot| !self.items.contains_key(slot)) {
            if left == 0 {
                break;
            }
            let count = left.min(max);
            changes.push((slot, with_count(item, count)));
            left -= count;
        }
        if left != 0 {
            return None;
        }
        for &(slot, item) in &changes {
            self.set(slot, Some(item));
        }
        Some(changes)
    }
}

fn with_count(mut item: Item, count: u16) -> Item {
    if let ItemTypeData::Consumable { amount } = &mut item.type_data {
        *amount = count;
    }
    item
}

/// What a source and target slot hold after a drag. The client does the same
/// arithmetic in 00D990E0 for bag, storage and pet slots: fill a matching
/// stack, exchange with anything else, or split into an empty slot.
pub(super) fn transfer(source: Item, target: Option<Item>, amount: u16) -> Result<(Option<Item>, Item), Error> {
    let count = source.stack_size();
    let splittable = matches!(source.type_data, ItemTypeData::Consumable { .. });
    if amount == 0 || amount > count || count > i16::MAX as u16 {
        return Err(Error::InvalidTarget);
    }
    let Some(target) = target else {
        return if amount == count {
            Ok((None, source))
        } else if splittable {
            Ok((Some(with_count(source, count - amount)), with_count(source, amount)))
        } else {
            Err(Error::InvalidTarget)
        };
    };
    let room = source.reference.max_stack_size.saturating_sub(target.stack_size());
    if splittable && room > 0 && source.same_stack_kind(&target) {
        // Never turn a stale count into a smaller merge than the client shows.
        if amount < room.min(count) {
            return Err(Error::InvalidTarget);
        }
        let moved = room.min(count);
        let left = (moved < count).then(|| with_count(source, count - moved));
        return Ok((left, with_count(target, target.stack_size() + moved)));
    }
    if amount != count {
        return Err(Error::InvalidTarget);
    }
    Ok((Some(target), source))
}

/// Quest items stay where the quest log counts them. A scroll in a pet bag
/// could hold the pet that carries it.
pub(super) fn may_be_carried(item: &Item) -> Result<(), Error> {
    if crate::game::loot::is_bound_reward(item)
        || crate::game::quest::is_quest_item(item)
        || is_companion_scroll(item.reference)
        || is_trade_goods(item.reference)
    {
        return Err(Error::CannotBeStored);
    }
    Ok(())
}

#[test]
fn bound_reward_cannot_be_carried_or_swapped_into_a_pet_bag() {
    let mut ordinary = super::tests::item(24423, TypeId(3, 3, 3, 3), 2);
    let mut def = ordinary.reference.clone();
    def.common.id = "ITEM_EVENT_REVERSE_RETURN_SCROLL".into();
    ordinary.reference = Box::leak(Box::new(def));
    let reward = Item { variance: Some(crate::game::loot::BOUND_REWARD), ..ordinary };
    assert!(may_be_carried(&ordinary).is_ok());
    assert!(matches!(may_be_carried(&reward), Err(Error::CannotBeStored)));
    let mut bag = PetBag::new(2);
    assert!(bag.add(ordinary).is_some());
    assert!(bag.add(reward).is_none());
    assert_eq!(bag.get(0).unwrap().stack_size(), 2);
    assert!(bag.get(1).is_none());
    // On withdrawal commands::plan_operation checks the item going back into the pet.
    let (back, placed) = transfer(ordinary, Some(reward), 2).unwrap();
    let back = back.unwrap();
    assert!(!back.same_stack_kind(&ordinary));
    assert!(matches!(may_be_carried(&back), Err(Error::CannotBeStored)));
    assert_eq!(placed.variance, None);
}

#[derive(Clone)]
pub(crate) struct Pet {
    pub id: u64,
    pub scroll_ref: u32,
    pub kind: Kind,
    pub model: &'static RefCharacterData,
    pub name: String,
    /// Opaque to the server: the options of the client's pickup window.
    pub settings: u32,
    pub expires_at: i64,
    /// Since the last level. The level belongs to the model.
    pub experience: u64,
    /// Zero is starving.
    pub hunger: u32,
    /// Zero is a dead pet. Only pets that fight keep it when they leave.
    pub hp: u32,
    /// Recomputed from the owner's job skills on each summon, never persisted.
    pub(super) transport: super::summons::TransportBonus,
    /// Level, satiety and skills of a fellow pet.
    pub fellow: Option<super::fellow::Fellow>,
    pub(super) bag: PetBag,
}

impl Pet {
    pub fn new(id: u64, scroll_ref: u32, kind: Kind, model: &'static RefCharacterData, expires_at: i64) -> Self {
        let largest = if kind == Kind::Transport { MAX_CARGO } else { MAX_PET_BAG };
        let mut pet = Self {
            id,
            scroll_ref,
            kind,
            model,
            name: String::new(),
            // 00754F9C enables automatic collection on the pickup pet's first window.
            settings: if kind == Kind::Pickup { 0x80 } else { 0 },
            expires_at,
            experience: 0,
            hunger: FULL_HUNGER,
            hp: 0,
            transport: Default::default(),
            fellow: (kind == Kind::Fellow).then(|| super::fellow::Fellow::new(model)),
            bag: PetBag::new(bag_size(model, largest)),
        };
        pet.hp = pet.full_hp();
        pet
    }

    /// The model of a fellow pet stays the same at every level.
    pub fn level(&self) -> u8 {
        self.fellow.as_ref().map_or(self.model.level, |fellow| fellow.level)
    }

    pub fn resting_state(&self) -> PetScrollState {
        if self.is_dead() {
            PetScrollState::Dead(self.record())
        } else {
            PetScrollState::Dismissed(self.record())
        }
    }

    pub fn expired(&self) -> bool {
        self.kind == Kind::Pickup && self.expires_at <= unix_now()
    }

    pub fn full_hp(&self) -> u32 {
        let base = self.fellow.as_ref().map_or(self.model.hp, |fellow| fellow.full_hp(self.model)).max(1);
        if self.kind == Kind::Transport { self.transport.hp(base) } else { base }
    }

    pub fn is_dead(&self) -> bool {
        self.kind.fights() && self.hp == 0
    }

    pub fn record(&self) -> PetScrollRecord {
        let left = (self.expires_at - unix_now()).clamp(0, i64::from(i32::MAX));
        PetScrollRecord::new(self.model.ref_id(), self.name.clone(), self.level(), left as u32)
    }
}

/// Column 61 of characterdata holds the bag size of a companion.
fn bag_size(model: &RefCharacterData, largest: u32) -> u8 {
    model.pickup_range.map_or(0, |size| u32::from(size.get()).min(largest) as u8)
}

/// The pets of the scrolls in one player's bag.
#[derive(Component)]
pub(crate) struct PetKeeper {
    pets: HashMap<u64, Pet>,
    pub(super) resume: Vec<u64>,
    /// A change of a pet and possibly the main bag is on its way to the database.
    pub(super) locked: bool,
    /// The transport whose sale is on its way to the database. Its row may be
    /// gone already, so nothing else may be saved about it.
    pub(super) selling: Option<u64>,
    /// A transport walks behind its owner.
    pub(super) leading: bool,
    /// Pets that are stored but could not be read. Their scrolls stay locked.
    pub(super) unreadable: HashSet<u64>,
    /// The player has a job and could sell the goods of a transport.
    pub(crate) working: bool,
    pub(crate) target_trade: bool,
    /// When cures and transport kits of a kind may be used again.
    pub(super) next_care: HashMap<[u8; 4], std::time::Duration>,
}

impl PetKeeper {
    pub(super) fn new(pets: impl IntoIterator<Item = Pet>) -> Self {
        Self { resume: Vec::new(), pets: pets.into_iter().map(|pet| (pet.id, pet)).collect(), locked: false, selling: None, leading: false, unreadable: HashSet::new(), working: true, target_trade: false, next_care: HashMap::new() }
    }

    /// A number that no pet of this player has.
    pub(super) fn fresh_id(&self) -> u64 {
        loop {
            let id = rand::rng().random_range(NEW_IDS);
            if self.get(id).is_none() && !self.unreadable.contains(&id) {
                return id;
            }
        }
    }

    pub(super) fn get(&self, id: u64) -> Option<&Pet> {
        self.pets.get(&id)
    }

    pub(super) fn get_mut(&mut self, id: u64) -> Option<&mut Pet> {
        self.pets.get_mut(&id)
    }

    pub(super) fn retire(&mut self, id: u64) {
        self.pets.remove(&id);
    }

    pub(super) fn clear_called_transport(&mut self) {
        if self.get(super::summons::CALLED).is_some_and(|pet| pet.bag.items().next().is_none()) {
            self.pets.remove(&super::summons::CALLED);
        }
    }

    pub(super) fn put(&mut self, pet: Pet) {
        self.pets.insert(pet.id, pet);
    }

    #[cfg(test)]
    pub(crate) fn pouch_for_test() -> Self {
        Self { target_trade: true, ..Self::new([]) }
    }

    #[cfg(test)]
    pub(crate) fn leading_for_test() -> Self {
        Self { leading: true, ..Self::new([]) }
    }

    #[cfg(test)]
    pub(crate) fn loaded_for_test() -> Self {
        let mut cart = Pet::new(1, 1, Kind::Transport, super::tests::model(), i64::MAX);
        cart.bag.set(0, Some(super::tests::item(1, silkroad_definitions::type_id::TypeId(3, 3, 8, 1), 1)));
        Self::new([cart])
    }

    pub(crate) fn has_bugle_cart(&self) -> bool {
        self.leading && !self.locked && self.pets.get(&super::summons::CALLED)
            .is_some_and(|cart| matches!(cart.model.common.ref_id, 35752..=35754) && !cart.is_dead() && cart.bag.items().next().is_none())
    }

    pub(crate) fn leads_transport(&self) -> bool {
        self.leading
    }

    // The Den accepts a specialty pouch, never a transport or stored physical cargo.
    pub(crate) fn blocks_den_travel(&self) -> bool {
        self.leading || self.locked || self.stores_cargo()
    }

    /// Ordinary gates and scrolls also block registered target pouches.
    pub(crate) fn has_cargo(&self) -> bool {
        self.leading || self.target_trade || (self.working && self.stores_cargo())
    }

    /// Goods that robbers could get at.
    pub(crate) fn has_goods(&self) -> bool {
        self.target_trade || self.stores_cargo()
    }

    pub(super) fn stores_cargo(&self) -> bool {
        self.pets.values().any(|pet| pet.kind == Kind::Transport && pet.bag.items().next().is_some())
    }

    /// The stored pet of a scroll. None if the scroll has none yet, also when
    /// its variance is a number that never belonged to a pet of this player.
    pub(super) fn of_scroll(&self, item: &Item) -> Result<Option<&Pet>, ()> {
        let Some(id) = pet_id(item) else { return Ok(None) };
        if self.unreadable.contains(&id) {
            return Err(());
        }
        Ok(self.get(id).filter(|pet| pet.scroll_ref == item.reference.common.ref_id))
    }

    /// How a scroll looks in a bag snapshot. Pets are never in the world at
    /// that point: entering the world shows them again afterwards.
    pub(crate) fn resting_scroll(&self, item: &Item) -> Option<PetScrollState> {
        let pet = self.of_scroll(item).ok()??;
        Some(pet.resting_state())
    }
}
