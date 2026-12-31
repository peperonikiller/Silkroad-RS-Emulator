use crate::{Change, ChangeTracked, MergeResult, Race};
use silkroad_data::itemdata::RefItemData;
use silkroad_data::DataEntry;
pub use silkroad_definitions::inventory::EquipmentSlot;
use silkroad_definitions::type_id::{
    ObjectAvatar, ObjectClothingPart, ObjectClothingType, ObjectConsumable, ObjectConsumableAmmo, ObjectEquippable, ObjectItem,
    ObjectJewelryType, ObjectRace, ObjectType, ObjectWeaponType,
};
use std::collections::HashMap;

const EQUIPMENT_SLOT_COUNT: u8 = 17;
const FIRST_BAG_SLOT: u8 = EQUIPMENT_SLOT_COUNT;
// 0xF2 to 0xFC hold worn job equipment, 0xFD is `EquipmentSlot::AvatarExtra`,
// 0xFE and 0xFF are reserved by the protocol.
const LAST_ITEM_SLOT: u8 = FIRST_JOB_SLOT - 1;
const FIRST_JOB_SLOT: u8 = EquipmentSlot::JobHead as u8;
const LAST_JOB_SLOT: u8 = EquipmentSlot::JobRightRing as u8;

/// A zero-based position in the bag section of the main inventory.
///
/// This deliberately does not expose the protocol's `17`-based representation.
#[derive(Debug, Copy, Clone, Eq, Hash, PartialEq, Ord, PartialOrd)]
pub struct BagSlot(u8);

impl BagSlot {
    pub const MAX_INDEX: u8 = LAST_ITEM_SLOT - FIRST_BAG_SLOT;

    pub const fn new(index: u8) -> Option<Self> {
        if index <= Self::MAX_INDEX {
            Some(Self(index))
        } else {
            None
        }
    }

    pub const fn index(self) -> u8 {
        self.0
    }

    const fn from_raw(raw: u8) -> Option<Self> {
        if raw >= FIRST_BAG_SLOT && raw <= LAST_ITEM_SLOT {
            Some(Self(raw - FIRST_BAG_SLOT))
        } else {
            None
        }
    }

    const fn as_raw(self) -> u8 {
        self.0 + FIRST_BAG_SLOT
    }
}

/// A semantic slot in the character's main inventory.
#[derive(Debug, Copy, Clone, Eq, Hash, PartialEq)]
pub enum MainInventorySlot {
    Equipment(EquipmentSlot),
    Bag(BagSlot),
}

impl MainInventorySlot {
    /// Decodes the representation shared by the protocol and current database schema.
    pub fn from_raw(raw: u8) -> Result<Self, InvalidInventorySlot> {
        if raw < EQUIPMENT_SLOT_COUNT || (FIRST_JOB_SLOT..=EquipmentSlot::AvatarExtra as u8).contains(&raw) {
            return Ok(Self::Equipment(
                raw.try_into().expect("every equipment slot value has a definition"),
            ));
        }

        BagSlot::from_raw(raw)
            .map(Self::Bag)
            .ok_or(InvalidInventorySlot::ReservedOrInvalid { raw })
    }

    /// A cell of the job equipment window. Messages count these cells from zero.
    pub const fn is_job(self) -> bool {
        matches!(self, Self::Equipment(slot) if slot as u8 >= FIRST_JOB_SLOT && slot as u8 <= LAST_JOB_SLOT)
    }

    /// Encodes this slot for the protocol or current database schema.
    pub const fn as_raw(self) -> u8 {
        match self {
            Self::Equipment(slot) => slot as u8,
            Self::Bag(slot) => slot.as_raw(),
        }
    }
}

impl From<EquipmentSlot> for MainInventorySlot {
    fn from(slot: EquipmentSlot) -> Self {
        Self::Equipment(slot)
    }
}

impl From<MainInventorySlot> for u8 {
    fn from(slot: MainInventorySlot) -> Self {
        slot.as_raw()
    }
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum InvalidInventorySlot {
    #[error("raw inventory slot {raw:#04X} is reserved or invalid")]
    ReservedOrInvalid { raw: u8 },
    #[error("inventory slot {raw:#04X} is outside inventory size {size}")]
    OutsideInventory { raw: u8, size: usize },
}

/// Whether an item kind is allowed in a specific equipment slot.
pub fn item_type_matches_equipment_slot(slot: EquipmentSlot, object_type: ObjectType) -> bool {
    let ObjectType::Item(item) = object_type else {
        return false;
    };
    match item {
        ObjectItem::Equippable(equipment) => match equipment {
            ObjectEquippable::Clothing(_, part) => match part {
                ObjectClothingPart::Head => slot == EquipmentSlot::HeadArmor,
                ObjectClothingPart::Shoulder => slot == EquipmentSlot::ShoulderArmor,
                ObjectClothingPart::Body => slot == EquipmentSlot::ChestArmor,
                ObjectClothingPart::Leg => slot == EquipmentSlot::LegArmor,
                ObjectClothingPart::Arm => slot == EquipmentSlot::WristArmor,
                ObjectClothingPart::Foot => slot == EquipmentSlot::FootArmor,
                ObjectClothingPart::Any => false,
            },
            ObjectEquippable::Shield(_) => slot == EquipmentSlot::SecondaryWeapon,
            ObjectEquippable::Jewelry(_, kind) => match kind {
                ObjectJewelryType::Earring => slot == EquipmentSlot::Earring,
                ObjectJewelryType::Necklace => slot == EquipmentSlot::Necklace,
                ObjectJewelryType::Ring => slot == EquipmentSlot::LeftRing || slot == EquipmentSlot::RightRing,
            },
            ObjectEquippable::Weapon(_) => slot == EquipmentSlot::Weapon,
            ObjectEquippable::Flag(_) => slot == EquipmentSlot::Special,
            ObjectEquippable::Avatar(part) => match part {
                ObjectAvatar::Hat => slot == EquipmentSlot::Extra13,
                ObjectAvatar::Dress => slot == EquipmentSlot::Extra14,
                ObjectAvatar::Attachment => slot == EquipmentSlot::Extra15,
                ObjectAvatar::ETC => slot == EquipmentSlot::AvatarExtra,
            },
            ObjectEquippable::DevilSpirit => slot == EquipmentSlot::Extra16,
            _ => false,
        },
        ObjectItem::Consumable(ObjectConsumable::Ammo(_)) => slot == EquipmentSlot::SecondaryWeapon,
        _ => false,
    }
}

/// Whether an item kind may be used by a character race.
pub fn item_type_matches_race(user_race: Race, object_type: ObjectType) -> bool {
    let ObjectType::Item(item) = object_type else {
        return false;
    };
    match item {
        ObjectItem::Equippable(equipment) => match equipment {
            ObjectEquippable::Clothing(kind, _) => match kind {
                ObjectClothingType::Garment | ObjectClothingType::Protector | ObjectClothingType::Armor => {
                    user_race == Race::Chinese
                },
                ObjectClothingType::Robe | ObjectClothingType::LightArmor | ObjectClothingType::HeavyArmor => {
                    user_race == Race::European
                },
            },
            ObjectEquippable::Shield(race) | ObjectEquippable::Jewelry(race, _) => match race {
                ObjectRace::Chinese => user_race == Race::Chinese,
                ObjectRace::European => user_race == Race::European,
            },
            ObjectEquippable::Weapon(kind) => match kind {
                ObjectWeaponType::Sword
                | ObjectWeaponType::Blade
                | ObjectWeaponType::Spear
                | ObjectWeaponType::Glavie
                | ObjectWeaponType::Bow => user_race == Race::Chinese,
                ObjectWeaponType::OneHandSword
                | ObjectWeaponType::TwoHandSword
                | ObjectWeaponType::Axe
                | ObjectWeaponType::WarlockStaff
                | ObjectWeaponType::Staff
                | ObjectWeaponType::Crossbow
                | ObjectWeaponType::Dagger
                | ObjectWeaponType::Harp
                | ObjectWeaponType::ClericRod => user_race == Race::European,
                ObjectWeaponType::FortressHammer => true,
                _ => false,
            },
            ObjectEquippable::Flag(_) | ObjectEquippable::Avatar(_) | ObjectEquippable::DevilSpirit => true,
            _ => false,
        },
        ObjectItem::Consumable(ObjectConsumable::Ammo(kind)) => match kind {
            ObjectConsumableAmmo::Arrows => user_race == Race::Chinese,
            ObjectConsumableAmmo::Bolts => user_race == Race::European,
        },
        _ => false,
    }
}

#[derive(Copy, Clone)]
pub struct Item {
    /// Non-zero packed option words, followed by unused entries.
    pub magic: [u64; 11],
    pub advanced: u8,
    /// -1 closed, 0 open, otherwise (item ref << 32) | skill ref.
    pub sockets: [i64; 3],
    pub reference: &'static RefItemData,
    pub variance: Option<u64>,
    pub type_data: ItemTypeData,
}

type DurabilityAdjuster = fn(u32, &[u64]) -> u32;
static DURABILITY_ADJUSTER: std::sync::OnceLock<DurabilityAdjuster> = std::sync::OnceLock::new();

pub fn register_durability_adjuster(f: DurabilityAdjuster) {
    let _ = DURABILITY_ADJUSTER.set(f);
}

pub fn adjusted_max_durability(base: u32, magic: &[u64]) -> u32 {
    DURABILITY_ADJUSTER.get().map_or(base, |adjust| adjust(base, magic))
}

impl Item {
    pub fn magic_options(&self) -> &[u64] {
        &self.magic[..self.magic.iter().position(|&word| word == 0).unwrap_or(self.magic.len())]
    }

    pub fn set_magic(&mut self, options: &[u64]) {
        self.magic.fill(0);
        self.magic[..options.len()].copy_from_slice(options);
    }

    pub fn saved_magic(&self) -> Vec<i64> {
        self.magic_options().iter().map(|&word| word as i64).collect()
    }

    pub fn max_durability(&self) -> u32 {
        adjusted_max_durability(self.reference.max_durability(self.variance.unwrap_or_default()), self.magic_options())
    }

    pub fn durability(&self) -> u32 {
        // Preserve the existing wire sentinel for items without durability.
        let max = self.max_durability().max(1);
        self.type_data.durability().unwrap_or(max).min(max)
    }

    pub fn repairable(&self) -> bool {
        matches!(self.type_data, ItemTypeData::Equipment { .. })
            && self.max_durability() > 1 && self.reference.repair_cost > 0
    }

    pub fn broken(&self) -> bool {
        self.repairable() && self.durability() == 0
    }

    pub fn stack_size(&self) -> u16 {
        match &self.type_data {
            ItemTypeData::Consumable { amount, .. } => *amount,
            _ => 1,
        }
    }

    /// The wire encodes an unset assimilation byte as zero.
    pub fn same_stack_kind(&self, other: &Item) -> bool {
        self.reference.ref_id() == other.reference.ref_id()
            && self.variance.unwrap_or_default() == other.variance.unwrap_or_default()
    }

    pub fn is_max_stacked(&self) -> bool {
        self.stack_size() >= self.reference.max_stack_size
    }

    pub fn upgrade_level(&self) -> u8 {
        match &self.type_data {
            ItemTypeData::Equipment { upgrade_level, .. } => upgrade_level.saturating_add(self.advanced),
            _ => 0,
        }
    }

    pub fn change_stack_size(&mut self, amount: i16) -> Result<(), MoveError> {
        self.type_data = match self.type_data {
            ItemTypeData::Consumable { amount: old_amount } => {
                // This is annoying because checked_add_signed is still in nightly
                if amount < 0 {
                    let to_subtract = amount.unsigned_abs();
                    if to_subtract > old_amount {
                        return Err(MoveError::Impossible);
                    } else {
                        ItemTypeData::Consumable {
                            amount: old_amount - to_subtract,
                        }
                    }
                } else {
                    ItemTypeData::Consumable {
                        amount: old_amount.checked_add(amount as u16).ok_or(MoveError::Impossible)?,
                    }
                }
            },
            _ => return Err(MoveError::NotStackable),
        };
        Ok(())
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub enum ItemTypeData {
    Equipment { upgrade_level: u8, durability: Option<u32> },
    COS,
    Consumable { amount: u16 },
    Gold { amount: u32 },
}

impl ItemTypeData {
    pub fn durability(&self) -> Option<u32> {
        match self {
            Self::Equipment { durability, .. } => *durability,
            _ => None,
        }
    }

    pub fn upgrade_level(&self) -> Option<u8> {
        match self {
            ItemTypeData::Equipment { upgrade_level, .. } => Some(*upgrade_level),
            _ => None,
        }
    }

    pub fn amount(&self) -> u32 {
        match self {
            ItemTypeData::Consumable { amount } => u32::from(*amount),
            ItemTypeData::Gold { amount } => *amount,
            _ => 1,
        }
    }
}

pub enum InventoryChange {
    AddItem {
        slot: MainInventorySlot,
        item: Item,
    },
    ChangeTypeData {
        slot: MainInventorySlot,
        old_item: ItemTypeData,
        new_item: ItemTypeData,
    },
    MoveItem {
        source_slot: MainInventorySlot,
        target_slot: MainInventorySlot,
    },
    RemoveItem {
        slot: MainInventorySlot,
    },
    Swap {
        first_slot: MainInventorySlot,
        second_slot: MainInventorySlot,
    },
}

impl Change for InventoryChange {
    fn merge(self, other: Self) -> MergeResult<InventoryChange> {
        match &self {
            InventoryChange::AddItem { slot, item } => match &other {
                InventoryChange::AddItem {
                    slot: new_slot,
                    item: new_item,
                } if *slot == *new_slot => {
                    // This should actually never happen, because it would mean the item got overwritten.
                    MergeResult::Merged(other)
                },
                InventoryChange::MoveItem {
                    source_slot,
                    target_slot,
                } if *source_slot == *slot => MergeResult::Merged(InventoryChange::AddItem {
                    item: *item,
                    slot: *target_slot,
                }),
                InventoryChange::RemoveItem { slot: removed_slot } if *slot == *removed_slot => MergeResult::Cancelled,
                InventoryChange::ChangeTypeData {
                    slot: changed_slot,
                    old_item,
                    new_item,
                } if *slot == *changed_slot && item.type_data == *old_item => {
                    MergeResult::Merged(InventoryChange::AddItem {
                        slot: *slot,
                        item: Item {
                            type_data: *new_item,
                            ..*item
                        },
                    })
                },
                InventoryChange::Swap {
                    first_slot,
                    second_slot,
                } if *first_slot == *slot || *second_slot == *slot => {
                    // The swap operation cannot really be merged with anything
                    // else and thus we want to prevent more checks by making
                    // them incompatible.
                    MergeResult::Incompatible(self, other)
                },
                _ => MergeResult::Unchanged(self, other),
            },
            InventoryChange::RemoveItem { slot } => match &other {
                InventoryChange::AddItem { slot: new_slot, .. } if *slot == *new_slot => {
                    // We _could_ handle this better if we knew the old item by checking if it matches
                    // but we won't bother for now
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::RemoveItem { slot: other_slot } if *slot == *other_slot => {
                    // This should never happen - just like two items added on the same slot.
                    // We should've have either encountered an add or a move before
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::MoveItem { source_slot, .. } if *slot == *source_slot => {
                    // Again something that should never happen - we cannot move an empty slot.
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::ChangeTypeData { slot: changed_slot, .. } if *slot == *changed_slot => {
                    // Again something that should never happen - we cannot change an empty slot.
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::Swap {
                    first_slot,
                    second_slot,
                } if *first_slot == *slot || *second_slot == *slot => {
                    // see above.
                    MergeResult::Incompatible(self, other)
                },
                _ => MergeResult::Unchanged(self, other),
            },
            InventoryChange::MoveItem {
                source_slot,
                target_slot,
            } => match &other {
                InventoryChange::AddItem { slot, .. } if *target_slot == *slot => {
                    // Should never happen
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::MoveItem {
                    source_slot: new_source,
                    target_slot: new_target,
                } if *target_slot == *new_source => MergeResult::Merged(InventoryChange::MoveItem {
                    source_slot: *source_slot,
                    target_slot: *new_target,
                }),
                InventoryChange::RemoveItem { slot } if *slot == *target_slot => {
                    MergeResult::Merged(InventoryChange::RemoveItem { slot: *source_slot })
                },
                InventoryChange::Swap {
                    first_slot,
                    second_slot,
                } if *second_slot == *target_slot
                    || *first_slot == *target_slot
                    || *second_slot == *source_slot
                    || *first_slot == *source_slot =>
                {
                    // We cannot merge a move followed by a swap.
                    MergeResult::Incompatible(self, other)
                },
                _ => MergeResult::Unchanged(self, other),
            },
            InventoryChange::ChangeTypeData {
                slot,
                new_item,
                old_item,
            } => match &other {
                InventoryChange::ChangeTypeData {
                    slot: other_slot,
                    new_item: changed_new,
                    old_item: changed_old,
                } if *slot == *other_slot => {
                    if *new_item == *changed_old {
                        MergeResult::Merged(InventoryChange::ChangeTypeData {
                            slot: *slot,
                            old_item: *old_item,
                            new_item: *changed_new,
                        })
                    } else {
                        MergeResult::Incompatible(self, other)
                    }
                },
                InventoryChange::MoveItem { source_slot, .. } if *source_slot == *slot => {
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::RemoveItem { slot: removed_slot } if *slot == *removed_slot => {
                    MergeResult::Merged(other)
                },
                InventoryChange::Swap {
                    first_slot,
                    second_slot,
                } if *first_slot == *slot || *second_slot == *slot => {
                    // see above
                    MergeResult::Incompatible(self, other)
                },
                _ => MergeResult::Unchanged(self, other),
            },
            InventoryChange::Swap {
                first_slot,
                second_slot,
            } => match &other {
                InventoryChange::AddItem { slot, .. }
                | InventoryChange::ChangeTypeData { slot, .. }
                | InventoryChange::RemoveItem { slot, .. }
                    if *slot == *first_slot || *slot == *second_slot =>
                {
                    // This would mean the item would be overwritten - shouldn't happen
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::MoveItem {
                    source_slot,
                    target_slot,
                } if *first_slot == *source_slot
                    || *first_slot == *target_slot
                    || *second_slot == *source_slot
                    || *second_slot == *target_slot =>
                {
                    MergeResult::Incompatible(self, other)
                },
                InventoryChange::Swap {
                    first_slot: other_first_slot,
                    second_slot: other_second_slot,
                } => {
                    if (*first_slot == *other_first_slot && *second_slot == *other_first_slot)
                        || (*first_slot == *other_second_slot && *second_slot == *other_first_slot)
                    {
                        MergeResult::Cancelled
                    } else if *first_slot == *other_first_slot
                        || *first_slot == *other_second_slot
                        || *second_slot == *other_first_slot
                        || *second_slot == *other_second_slot
                    {
                        MergeResult::Incompatible(self, other)
                    } else {
                        MergeResult::Unchanged(self, other)
                    }
                },
                _ => MergeResult::Unchanged(self, other),
            },
        }
    }
}

pub struct Inventory {
    size: usize,
    // TODO: wouldn't this make more sense as an array of N size?
    items: HashMap<MainInventorySlot, Item>,
    changes: Vec<InventoryChange>,
}

impl Inventory {
    pub fn new(size: usize) -> Self {
        assert!(
            size > usize::from(EQUIPMENT_SLOT_COUNT),
            "inventory must contain at least one bag slot"
        );
        assert!(
            size <= usize::from(LAST_ITEM_SLOT) + 1,
            "inventory is too large for the protocol"
        );
        Inventory {
            size,
            items: HashMap::new(),
            changes: Vec::new(),
        }
    }

    pub fn preview(&self) -> Self {
        Self { size: self.size, items: self.items.clone(), changes: Vec::new() }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Extend in place. Slot indices stay stable and the reserved protocol
    /// slots 0xfe/0xff remain out of bounds even after expansion.
    pub fn expand_bag(&mut self, slots: usize) -> Option<usize> {
        let size = self.size.checked_add(slots)?;
        if size > usize::from(LAST_ITEM_SLOT) + 1 {
            return None;
        }
        self.size = size;
        Some(size)
    }

    /// Decodes and validates a protocol slot for this inventory. No message
    /// names worn job equipment this way, so those slots are refused here.
    pub fn slot_from_raw(&self, raw: u8) -> Result<MainInventorySlot, InvalidInventorySlot> {
        let slot = MainInventorySlot::from_raw(raw)?;
        if slot.is_job() {
            return Err(InvalidInventorySlot::ReservedOrInvalid { raw });
        }
        self.ensure_slot(slot)?;
        Ok(slot)
    }

    fn ensure_slot(&self, slot: MainInventorySlot) -> Result<(), InvalidInventorySlot> {
        let raw = slot.as_raw();
        if usize::from(raw) < self.size || matches!(slot, MainInventorySlot::Equipment(_)) {
            Ok(())
        } else {
            Err(InvalidInventorySlot::OutsideInventory { raw, size: self.size })
        }
    }

    /// Use the same ordered change stream as moves, sales and pickups.
    pub fn set_durability(&mut self, slot: MainInventorySlot, value: u32) -> bool {
        let Some(item) = self.items.get_mut(&slot) else { return false };
        if !item.repairable() { return false; }
        let max = item.max_durability();
        if item.durability() == value.min(max) { return false; }
        let old_item = item.type_data;
        if let ItemTypeData::Equipment { durability, .. } = &mut item.type_data {
            *durability = (value < max).then_some(value);
        }
        self.changes.push(InventoryChange::ChangeTypeData { slot, old_item, new_item: item.type_data });
        true
    }

    pub fn get_item_at(&self, slot: MainInventorySlot) -> Option<&Item> {
        self.items.get(&slot)
    }

    /// Worn equipment that everybody sees and that always counts. Job equipment
    /// is neither, see `job_items`.
    pub fn equipment_items(&self) -> impl Iterator<Item = (EquipmentSlot, &Item)> {
        self.worn(false)
    }

    /// What is in the job equipment window.
    pub fn job_items(&self) -> impl Iterator<Item = (EquipmentSlot, &Item)> {
        self.worn(true)
    }

    fn worn(&self, job: bool) -> impl Iterator<Item = (EquipmentSlot, &Item)> {
        self.items.iter().filter_map(move |(slot, item)| match slot {
            MainInventorySlot::Equipment(worn) if slot.is_job() == job => Some((*worn, item)),
            _ => None,
        })
    }

    pub fn items(&self) -> impl Iterator<Item = (MainInventorySlot, &Item)> {
        self.items.iter().map(|(slot, item)| (*slot, item))
    }

    pub fn weapon(&self) -> Option<&Item> {
        self.get_equipment_item(EquipmentSlot::Weapon)
    }

    fn bag_slots(&self) -> impl Iterator<Item = MainInventorySlot> {
        (FIRST_BAG_SLOT..self.size as u8)
            .map(|raw| MainInventorySlot::from_raw(raw).expect("inventory size excludes reserved protocol slots"))
    }

    /// First unoccupied bag cell in the order used by native item insertion.
    pub fn empty_slot(&self) -> Option<MainInventorySlot> {
        self.bag_slots().find(|slot| !self.items.contains_key(slot))
    }

    pub fn move_item(
        &mut self,
        source: MainInventorySlot,
        target: MainInventorySlot,
        amount: u16,
    ) -> Result<u16, MoveError> {
        self.ensure_slot(source)?;
        self.ensure_slot(target)?;

        if source == target {
            return Err(MoveError::Impossible);
        }
        // 1.696 sends the full count for a regular bag drag. A smaller count
        // into an empty bag cell splits the stack (native 00D990E0).
        let bag_pair = matches!((source, target), (MainInventorySlot::Bag(_), MainInventorySlot::Bag(_)));
        if bag_pair {
            let item = self.items.get(&source).ok_or(MoveError::ItemDoesNotExist)?;
            let count = item.stack_size();
            if amount == 0 || amount > count {
                return Err(MoveError::Impossible);
            }
            if amount < count {
                if let Some(other) = self.items.get(&target) {
                    // A populated destination can only receive a standard capped
                    // merge. Never turn a stale split request into an item swap.
                    if !item.same_stack_kind(other) || other.is_max_stacked()
                        || amount < other.reference.max_stack_size.saturating_sub(other.stack_size()).min(count)
                    {
                        return Err(MoveError::Impossible);
                    }
                } else {
                    if !matches!(item.type_data, ItemTypeData::Consumable { .. })
                        || !matches!(item.reference.common.type_id, silkroad_definitions::type_id::TypeId(3, 3, _, _))
                        || count > item.reference.max_stack_size
                        || count > i16::MAX as u16
                    {
                        return Err(MoveError::NotStackable);
                    }
                    let stack = self.take_from_slot(source, amount)?;
                    self.put_item_at(target, stack)?;
                    return Ok(amount);
                }
            }
        }

        // Compute on copies. A rejected count or stack type must leave both
        // slots and their queued database changes intact.
        if let Some(mut source_item) = self.items.get(&source).copied() {
            if let Some(mut target_item) = self.items.get(&target).copied() {
                let max = source_item.reference.max_stack_size;
                if source_item.same_stack_kind(&target_item) && max > 1
                {
                    if !(1..=max).contains(&target_item.stack_size()) || !(1..=max).contains(&source_item.stack_size()) {
                        return Err(MoveError::Impossible);
                    }
                    // In 1.696 an equipment drag swaps the complete stacks,
                    // even when the overlap field is one and both stacks fit.
                    if !bag_pair {
                        self.swap_occupied(source, target, source_item, target_item);
                        return Ok(amount);
                    }
                    let available_on_target_stack = max - target_item.stack_size();
                    if available_on_target_stack == 0 {
                        // 1.696 00D9940E exchanges counts for a full bag target.
                        if source_item.stack_size() < max {
                            self.swap_occupied(source, target, source_item, target_item);
                            return Ok(amount);
                        }
                        return Ok(0);
                    }

                    let moved = amount.min(available_on_target_stack).min(source_item.stack_size());
                    let old_type_data = target_item.type_data;
                    target_item.change_stack_size(i16::try_from(moved).map_err(|_| MoveError::Impossible)?)?;
                    let new_type_data = target_item.type_data;
                    if moved == source_item.stack_size() {
                        self.items.remove(&source);
                        self.changes.push(InventoryChange::RemoveItem { slot: source });
                    } else {
                        let old_data = source_item.type_data;
                        source_item.change_stack_size(-i16::try_from(moved).map_err(|_| MoveError::Impossible)?)?;
                        let new_data = source_item.type_data;
                        self.changes.push(InventoryChange::ChangeTypeData {
                            slot: source,
                            old_item: old_data,
                            new_item: new_data,
                        });
                        self.items.insert(source, source_item);
                    }
                    self.changes.push(InventoryChange::ChangeTypeData {
                        slot: target,
                        old_item: old_type_data,
                        new_item: new_type_data,
                    });
                    self.items.insert(target, target_item);
                    return Ok(moved);
                } else {
                    self.swap_occupied(source, target, source_item, target_item);
                }
            } else {
                self.items.remove(&source);
                self.changes.push(InventoryChange::MoveItem {
                    source_slot: source,
                    target_slot: target,
                });
                self.items.insert(target, source_item);
            }
        } else {
            return Err(MoveError::ItemDoesNotExist);
        }

        Ok(amount)
    }

    fn swap_occupied(&mut self, source: MainInventorySlot, target: MainInventorySlot, from: Item, to: Item) {
        self.changes.push(InventoryChange::Swap { first_slot: source, second_slot: target });
        self.items.insert(target, from);
        self.items.insert(source, to);
    }

    pub fn get_equipment_item(&self, slot: EquipmentSlot) -> Option<&Item> {
        self.items.get(&slot.into())
    }

    pub fn set_item(&mut self, slot: MainInventorySlot, item: Item) -> Result<(), InvalidInventorySlot> {
        self.ensure_slot(slot)?;
        self.items.insert(slot, item);
        Ok(())
    }

    /// Places `item` at `slot` and records a tracked persistence change (`AddItem` / upsert).
    pub fn put_item_at(&mut self, slot: MainInventorySlot, item: Item) -> Result<(), InvalidInventorySlot> {
        self.ensure_slot(slot)?;
        self.items.insert(slot, item);
        self.changes.push(InventoryChange::AddItem { slot, item });
        Ok(())
    }

    /// Removes and returns the item at `slot`, recording a tracked `RemoveItem` change if present.
    pub fn remove_from_slot(&mut self, slot: MainInventorySlot) -> Option<Item> {
        let removed = self.items.remove(&slot)?;
        self.changes.push(InventoryChange::RemoveItem { slot });
        Some(removed)
    }

    fn find_slots_matching(&self, item: Item) -> impl Iterator<Item = MainInventorySlot> + '_ {
        self.items
            .iter()
            .filter(move |(_, existing)| existing.same_stack_kind(&item))
            .map(|(slot, _)| slot)
            .copied()
    }

    /// B034/06 replaces each destination slot. Report every changed stack once.
    pub fn add_pickup(&mut self, item: Item) -> Option<impl Iterator<Item = (MainInventorySlot, Item)> + '_> {
        let start = self.changes.len();
        self.add_item(item)?;
        Some(self.changes[start..].iter().map(|change| {
            let slot = match *change {
                InventoryChange::ChangeTypeData { slot, .. } | InventoryChange::AddItem { slot, .. } => slot,
                _ => unreachable!("add_item only adds or updates stacks"),
            };
            (slot, self.items[&slot])
        }))
    }

    pub fn add_item(&mut self, mut item: Item) -> Option<MainInventorySlot> {
        let max = item.reference.max_stack_size;
        let mut left = match item.type_data {
            ItemTypeData::Consumable { amount } if max > 1 => amount,
            _ => {
                let slot = self.empty_slot()?;
                self.put_item_at(slot, item).ok()?;
                return Some(slot);
            }
        };
        if left == 0 || left > max {
            return None;
        }
        // The item map has no stable order. Plan all increments before writing
        // any of them so a full backpack can refuse the entire pickup.
        let mut matching: Vec<_> = self.find_slots_matching(item).collect();
        matching.sort_unstable_by_key(|slot| slot.as_raw());
        let mut fills = Vec::new();
        for slot in matching {
            let ItemTypeData::Consumable { amount } = self.items[&slot].type_data else { continue };
            let added = left.min(max.saturating_sub(amount));
            if added > 0 {
                fills.push((slot, amount + added));
                left -= added;
                if left == 0 {
                    break;
                }
            }
        }
        let destination = if left > 0 { self.empty_slot()? } else { fills.last()?.0 };
        for (slot, amount) in fills {
            let existing = self.items.get_mut(&slot).expect("planned stack is still present");
            let old_item = existing.type_data;
            existing.type_data = ItemTypeData::Consumable { amount };
            self.changes.push(InventoryChange::ChangeTypeData { slot, old_item, new_item: existing.type_data });
        }
        if left > 0 {
            item.type_data = ItemTypeData::Consumable { amount: left };
            self.put_item_at(destination, item).expect("empty slot belongs to this inventory");
        }
        Some(destination)
    }

    pub fn take_from_slot(&mut self, slot: MainInventorySlot, amount: u16) -> Result<Item, MoveError> {
        let existing = self.items.get_mut(&slot).ok_or(MoveError::ItemDoesNotExist)?;
        if existing.stack_size() <= amount {
            let item = self.items.remove(&slot).unwrap();
            self.changes.push(InventoryChange::RemoveItem { slot });
            Ok(item)
        } else {
            let old_data = existing.type_data;
            existing.change_stack_size(-(amount as i16))?;
            self.changes.push(InventoryChange::ChangeTypeData {
                slot,
                old_item: old_data,
                new_item: existing.type_data,
            });
            let mut split_item = *existing;
            split_item.type_data = ItemTypeData::Consumable { amount };
            Ok(split_item)
        }
    }

    pub fn remove_item(&mut self, item: Item) -> Result<u16, MoveError> {
        let mut to_remove = item.stack_size();
        let mut removed = 0;
        for i in self.find_slots_matching(item).collect::<Vec<_>>() {
            let existing = self
                .items
                .get_mut(&i)
                .expect("Item should still exist just after checking");
            if to_remove > 1 {
                if existing.stack_size() > to_remove {
                    let old_data = existing.type_data;
                    existing.change_stack_size(-(to_remove as i16))?;
                    self.changes.push(InventoryChange::ChangeTypeData {
                        slot: i,
                        old_item: old_data,
                        new_item: existing.type_data,
                    });
                    removed += to_remove;
                    to_remove = 0;
                    break;
                } else {
                    removed += existing.stack_size();
                    to_remove = to_remove.saturating_sub(existing.stack_size());
                    self.items.remove(&i);
                    self.changes.push(InventoryChange::RemoveItem { slot: i });
                }
            } else {
                self.items.remove(&i);
                self.changes.push(InventoryChange::RemoveItem { slot: i });
                removed += 1;
                break;
            }
        }
        Ok(removed)
    }
}

impl ChangeTracked for Inventory {
    type ChangeItem = InventoryChange;

    fn changes(&mut self) -> Vec<InventoryChange> {
        std::mem::take(&mut self.changes)
    }
}

impl Default for Inventory {
    fn default() -> Self {
        Inventory::new(49)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    #[error("item does not exist")]
    ItemDoesNotExist,
    #[error("item is not stackable")]
    NotStackable,
    #[error("inventory operation is impossible")]
    Impossible,
    #[error(transparent)]
    InvalidSlot(#[from] InvalidInventorySlot),
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ToOptimizedChange;
    use once_cell::sync::Lazy;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::RefBiologicalType;
    use silkroad_definitions::type_id::{ObjectConsumable, ObjectConsumableRecovery, ObjectItem, ObjectType};
    use std::ops::Deref;

    static FIRST_ITEM_DATA: Lazy<RefItemData> = Lazy::new(|| RefItemData {
        common: RefCommon {
            service: true,
            ref_id: 1,
            id: "TestItem".to_string(),
            type_id: ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Recovery(
                ObjectConsumableRecovery::HP,
            )))
            .type_id(),
            country: RefOrigin::Chinese,
            despawn_time: Default::default(),
        },
        price: 100,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: silkroad_data::itemdata::RefItemRarity::General,
        can_drop: true,
        public_drop: false,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: false,
        max_stack_size: 50,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [0, 0, 0, 0],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    });

    static SECOND_ITEM_DATA: Lazy<RefItemData> = Lazy::new(|| RefItemData {
        common: RefCommon {
            service: true,
            ref_id: 2,
            id: "TestItem2".to_string(),
            type_id: ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Recovery(
                ObjectConsumableRecovery::HP,
            )))
            .type_id(),
            country: RefOrigin::Chinese,
            despawn_time: Default::default(),
        },
        price: 100,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: silkroad_data::itemdata::RefItemRarity::General,
        can_drop: true,
        public_drop: false,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: false,
        max_stack_size: 50,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [0, 0, 0, 0],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    });

    fn bag(index: u8) -> MainInventorySlot {
        MainInventorySlot::Bag(BagSlot::new(index).unwrap())
    }

    #[test]
    fn alchemy_survives_a_coalesced_durability_change() {
        let slot = MainInventorySlot::from_raw(17).unwrap();
        let mut item = Item {
            magic: [0; 11],
            advanced: 2,
            sockets: [0, -1, -1],
            reference: FIRST_ITEM_DATA.deref(),
            variance: Some(17),
            type_data: ItemTypeData::Equipment { upgrade_level: 4, durability: None },
        };
        item.set_magic(&[(2_u64 << 32) | 11]);
        let change = InventoryChange::AddItem { slot, item };
        let new_item = ItemTypeData::Equipment { upgrade_level: 4, durability: Some(30) };
        let merged = change.merge(InventoryChange::ChangeTypeData { slot, old_item: item.type_data, new_item });
        let MergeResult::Merged(InventoryChange::AddItem { item: saved, .. }) = merged else {
            panic!("expected one gear write");
        };
        assert!(saved.type_data == new_item);
        assert_eq!(saved.magic, item.magic);
        assert_eq!(saved.sockets, item.sockets);
        assert_eq!(saved.advanced, 2);
        assert_eq!(saved.variance, item.variance);
    }

    #[test]
    fn pickup_uses_combined_space_or_changes_nothing() {
        let stack = |amount| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: SECOND_ITEM_DATA.deref(),
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        };
        let mut inv = Inventory::new(20);
        inv.set_item(bag(2), stack(47)).unwrap();
        inv.set_item(bag(0), stack(48)).unwrap();
        inv.set_item(bag(1), Item { variance: Some(7), ..stack(2) }).unwrap();
        assert!(inv.add_pickup(stack(6)).is_none());
        assert!(inv.changes().is_empty());
        assert_eq!(inv.get_item_at(bag(0)).unwrap().stack_size(), 48);
        assert_eq!(inv.get_item_at(bag(2)).unwrap().stack_size(), 47);

        let updates = inv.add_pickup(stack(5)).unwrap()
            .map(|(slot, item)| (slot, item.stack_size())).collect::<Vec<_>>();
        assert_eq!(updates, [(bag(0), 50), (bag(2), 50)]);
        assert_eq!(inv.get_item_at(bag(1)).unwrap().stack_size(), 2);
        assert_eq!(inv.changes.len(), 2);
        assert!(inv.add_pickup(stack(5)).is_none());
        assert_eq!(inv.changes().len(), 2);
        inv.set_item(bag(0), stack(48)).unwrap();
        inv.set_item(bag(2), stack(47)).unwrap();
        inv.expand_bag(1).unwrap();
        let updates = inv.add_pickup(stack(6)).unwrap()
            .map(|(slot, item)| (slot, item.stack_size())).collect::<Vec<_>>();
        assert_eq!(updates, [(bag(0), 50), (bag(2), 50), (bag(3), 1)]);
        assert_eq!(inv.changes().len(), 3);
    }

    #[test]
    fn pickup_reports_final_counts_and_keeps_persistence_changes() {
        let mut inv = Inventory::default();
        let stack = |amount| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: SECOND_ITEM_DATA.deref(), variance: None,
            type_data: ItemTypeData::Consumable { amount },
        };
        inv.add_item(stack(48)).unwrap();
        let totals = |inv: &mut Inventory, amount| inv.add_pickup(stack(amount)).unwrap()
            .map(|(slot, item)| (slot, item.stack_size())).collect::<Vec<_>>();
        assert_eq!(totals(&mut inv, 1), vec![(bag(0), 49)]);
        assert_eq!(totals(&mut inv, 3), vec![(bag(0), 50), (bag(1), 2)]);
        assert_eq!(inv.changes().len(), 4);
    }

    #[test]
    fn main_inventory_slots_translate_at_the_raw_seam() {
        assert_eq!(
            MainInventorySlot::from_raw(0).unwrap(),
            MainInventorySlot::Equipment(EquipmentSlot::HeadArmor)
        );
        assert_eq!(
            MainInventorySlot::from_raw(1).unwrap(),
            MainInventorySlot::Equipment(EquipmentSlot::ChestArmor)
        );
        assert_eq!(
            MainInventorySlot::from_raw(2).unwrap(),
            MainInventorySlot::Equipment(EquipmentSlot::ShoulderArmor)
        );
        assert_eq!(MainInventorySlot::from_raw(17).unwrap(), bag(0));
        assert_eq!(MainInventorySlot::from_raw(49).unwrap(), bag(32));
        assert_eq!(u8::from(bag(0)), 17);
        assert_eq!(u8::from(bag(32)), 49);
        assert_eq!(
            MainInventorySlot::from_raw(0xFE),
            Err(InvalidInventorySlot::ReservedOrInvalid { raw: 0xFE })
        );
        assert_eq!(
            MainInventorySlot::from_raw(0xFF),
            Err(InvalidInventorySlot::ReservedOrInvalid { raw: 0xFF })
        );
    }

    #[test]
    fn inventory_validates_slots_against_its_size() {
        let inventory = Inventory::new(18);
        assert_eq!(inventory.slot_from_raw(17), Ok(bag(0)));
        assert_eq!(
            inventory.slot_from_raw(18),
            Err(InvalidInventorySlot::OutsideInventory { raw: 18, size: 18 })
        );
    }

    #[test]
    pub fn simple_inventory_tracking() {
        let mut inv = Inventory::default();

        let reference = FIRST_ITEM_DATA.deref();
        let slot = inv
            .add_item(Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                variance: None,
                reference,
                type_data: ItemTypeData::Consumable { amount: 5 },
            })
            .unwrap();

        let other_slot = inv
            .add_item(Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                variance: None,
                reference,
                type_data: ItemTypeData::Consumable { amount: 5 },
            })
            .unwrap();

        assert_eq!(slot, other_slot);
        let changes = inv.changes();
        assert_eq!(2, changes.len());
        let mut optimized = changes.optimize();
        assert_eq!(1, optimized.len());
        assert!(matches!(
            optimized.pop().unwrap(),
            InventoryChange::AddItem { slot: changed_slot, .. } if changed_slot == slot
        ));
    }

    #[test]
    pub fn test_different_items() {
        let mut inv = Inventory::default();

        let first_item = FIRST_ITEM_DATA.deref();
        let second_item = SECOND_ITEM_DATA.deref();

        let first_slot = inv
            .add_item(Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: first_item,
                variance: None,
                type_data: ItemTypeData::Consumable { amount: 5 },
            })
            .unwrap();
        let second_slot = inv
            .add_item(Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: second_item,
                variance: None,
                type_data: ItemTypeData::Consumable { amount: 5 },
            })
            .unwrap();
        assert_ne!(first_slot, second_slot);

        let changes = inv.changes();
        assert_eq!(2, changes.len());
        let optimized = changes.optimize();
        assert_eq!(2, optimized.len());
    }

    #[test]
    fn bag_split_preserves_counts_and_reports_both_changes() {
        let mut inv = Inventory::new(20);
        let stack = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: &FIRST_ITEM_DATA,
            variance: Some(42),
            type_data: ItemTypeData::Consumable { amount: 10 },
        };
        inv.set_item(bag(0), stack).unwrap();
        inv.set_item(bag(2), Item { reference: &SECOND_ITEM_DATA, ..stack }).unwrap();
        for (to, count) in [(1, 0), (1, 11), (1, u16::MAX), (0, 4), (2, 4), (3, 4)] {
            assert!(inv.move_item(bag(0), bag(to), count).is_err());
            assert!(inv.changes().is_empty());
        }
        assert_eq!(inv.move_item(bag(0), bag(1), 3).unwrap(), 3);
        for (slot, count) in [(0, 7), (1, 3)] {
            let item = inv.get_item_at(bag(slot)).unwrap();
            assert_eq!(item.reference, stack.reference);
            assert_eq!(item.variance, Some(42));
            assert_eq!(item.stack_size(), count);
        }
        assert!(matches!(inv.changes().as_slice(), [
            InventoryChange::ChangeTypeData { .. }, InventoryChange::AddItem { .. }
        ]));
        assert!(inv.move_item(bag(0), bag(1), 3).is_err());
        assert!(inv.changes().is_empty());
        assert_eq!(inv.move_item(bag(1), bag(0), 3).unwrap(), 3);
        assert_eq!(inv.get_item_at(bag(0)).unwrap().stack_size(), 10);
        assert!(inv.get_item_at(bag(1)).is_none());
        assert_eq!(inv.move_item(bag(0), bag(1), 10).unwrap(), 10);
        assert!(inv.get_item_at(bag(0)).is_none());
        assert_eq!(inv.get_item_at(bag(1)).unwrap().stack_size(), 10);
    }

    #[test]
    fn occupied_offhand_swaps_whole_stacks_in_both_directions() {
        let stack = |amount| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: &FIRST_ITEM_DATA,
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        };
        let mut inv = Inventory::new(19);
        let hand = MainInventorySlot::from_raw(7).unwrap();
        for count in [10, 50] {
            inv.set_item(hand, stack(20)).unwrap();
            inv.set_item(bag(0), stack(count)).unwrap();
            for (from, to) in [(hand, bag(0)), (bag(0), hand)] {
                assert_eq!(inv.move_item(from, to, 1).unwrap(), 1);
                assert_eq!(inv.get_item_at(from).unwrap().stack_size(), count);
                assert_eq!(inv.get_item_at(to).unwrap().stack_size(), 20);
                assert!(matches!(inv.changes().as_slice(), [InventoryChange::Swap { .. }]));
            }
        }
    }

    #[test]
    fn bag_full_stack_swaps_only_on_whole_drags_and_keeps_capped_merges() {
        let stack = |amount| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: &FIRST_ITEM_DATA,
            variance: None,
            type_data: ItemTypeData::Consumable { amount },
        };
        let mut inv = Inventory::new(19);
        let counts = |inv: &Inventory| [0, 1].map(|i| inv.get_item_at(bag(i)).unwrap().stack_size());
        inv.set_item(bag(0), stack(12)).unwrap();
        inv.set_item(bag(1), stack(50)).unwrap();
        for n in [0, 5, 13] {
            assert!(inv.move_item(bag(0), bag(1), n).is_err());
            assert_eq!(counts(&inv), [12, 50]);
            assert!(inv.changes().is_empty());
        }
        assert_eq!(inv.move_item(bag(0), bag(1), 12).unwrap(), 12);
        assert_eq!(counts(&inv), [50, 12]);
        assert!(matches!(inv.changes().as_slice(), [InventoryChange::Swap { .. }]));
        assert_eq!(inv.move_item(bag(0), bag(1), 50).unwrap(), 38);
        assert_eq!(counts(&inv), [12, 50]);
        assert_eq!(inv.changes().len(), 2);
        inv.set_item(bag(0), stack(50)).unwrap();
        assert_eq!(inv.move_item(bag(0), bag(1), 50).unwrap(), 0);
        assert!(inv.changes().is_empty());
        inv.set_item(bag(1), stack(51)).unwrap();
        assert!(inv.move_item(bag(0), bag(1), 50).is_err());
        assert_eq!(counts(&inv), [50, 51]);
        assert!(inv.changes().is_empty());
    }

    #[test]
    fn inventory_regressions() {
        let reference = FIRST_ITEM_DATA.deref();
        let item = |amount| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            variance: None,
            reference,
            type_data: ItemTypeData::Consumable { amount },
        };

        let mut inv = Inventory::default();
        inv.set_item(bag(0), item(10)).unwrap();
        inv.set_item(bag(1), item(45)).unwrap();
        assert_eq!(5, inv.move_item(bag(0), bag(1), 5).unwrap());
        assert_eq!(5, inv.get_item_at(bag(0)).unwrap().stack_size());

        let mut full = Inventory::new(18);
        full.set_item(bag(0), item(45)).unwrap();
        assert_eq!(None, full.add_item(item(10)));
        assert_eq!(45, full.get_item_at(bag(0)).unwrap().stack_size());
        assert!(full.changes().is_empty());

        let mut overflow = item(u16::MAX);
        assert!(overflow.change_stack_size(1).is_err());
        assert_eq!(u16::MAX, overflow.stack_size());

        let mut remove = Inventory::default();
        remove.set_item(bag(0), item(10)).unwrap();
        remove.remove_item(item(4)).unwrap();
        assert_eq!(6, remove.get_item_at(bag(0)).unwrap().stack_size());
        assert!(matches!(
            remove.changes().as_slice(),
            [InventoryChange::ChangeTypeData { slot, .. }] if *slot == bag(0)
        ));
    }

    #[test]
    pub fn test_remove_item() {
        let mut inv = Inventory::default();

        let item_ref = FIRST_ITEM_DATA.deref();
        let item = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            variance: None,
            reference: item_ref,
            type_data: ItemTypeData::Consumable { amount: 5 },
        };
        let slot = inv.add_item(item).unwrap();
        let _ = inv.changes(); // consume the changes
        inv.remove_item(item).unwrap();
        assert_eq!(0, inv.items().count());
        let mut changes = inv.changes();
        assert_eq!(1, changes.len());
        assert!(matches!(
            changes.pop().unwrap(),
            InventoryChange::RemoveItem { slot: removed_slot } if removed_slot == slot
        ));
    }
}
