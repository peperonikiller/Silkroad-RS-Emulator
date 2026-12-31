use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

/// Native 1.696 clamps the quantity of a single storage gold move in both directions.
pub const STORAGE_GOLD_TRANSFER_MAX: u64 = 1_000_000_000;

/// 1.696 clamps operation 0A separately from personal storage transfers.
pub const GOLD_DROP_MAX: u64 = 100_000_000;

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Debug)]
pub enum InventoryOperationRequest {
    #[silkroad(value = 0x23)]
    UnequipAvatar { avatar: u8, bag: u8 },
    #[silkroad(value = 0x24)]
    EquipAvatar { bag: u8, avatar: u8 },
    /// The job equipment window. 008782C0 writes an amount in both directions,
    /// but 00881C36 never sets it for the request.
    #[silkroad(value = 0x2F)]
    EquipJob { bag: u8, cell: u8, amount: u16 },
    #[silkroad(value = 0x30)]
    UnequipJob { cell: u8, bag: u8, amount: u16 },
    #[silkroad(value = 0x00)]
    Move { source: u8, target: u8, amount: u16 },
    #[silkroad(value = 0x01)]
    MoveChest {
        source: u8,
        target: u8,
        amount: u16,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x02)]
    DepositItem {
        inventory_slot: u8,
        chest_slot: u8,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x03)]
    WithdrawItem {
        chest_slot: u8,
        inventory_slot: u8,
        npc_unique_id: u32,
    },
    // The client supplies the absolute bag slot only. The server selects a trade slot.
    #[silkroad(value = 0x04)]
    OfferItem { inventory_slot: u8 },
    #[silkroad(value = 0x05)]
    RemoveOffer { trade_slot: u8 },
    #[silkroad(value = 0x0D)]
    OfferGold { amount: u64 },
    #[silkroad(value = 0x0A)]
    DropGold { amount: u64 },
    #[silkroad(value = 0x0B)]
    WithdrawGold { amount: u64 },
    #[silkroad(value = 0x0C)]
    DepositGold { amount: u64 },
    #[silkroad(value = 0x06)]
    PickupItem { unique_id: u32 },
    #[silkroad(value = 0x08)]
    BuyItem {
        tab: u8,
        slot: u8,
        amount: u16,
        npc_unique_id: u32,
    },
    /// Token dealer purchase. The amount counts packages, as for 0x08.
    #[silkroad(value = 0x2B)]
    BuyWithTokens {
        tab: u8,
        slot: u8,
        amount: u16,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x09)]
    SellItem {
        slot: u8,
        amount: u16,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x07)]
    DropItem { slot: u8 },
    /// 1.696 codec 008781B0. Pet slots count from zero over all pages.
    #[silkroad(value = 0x10)]
    MovePetItem { pet: u32, source: u8, target: u8, amount: u16 },
    #[silkroad(value = 0x12)]
    DropPetItem { pet: u32, slot: u8 },
    /// Trade goods go straight into a transport (008767A8, 00876FE0).
    #[silkroad(value = 0x13)]
    BuyCargo { pet: u32, tab: u8, slot: u8, amount: u16, npc_unique_id: u32 },
    /// 00877E00.
    #[silkroad(value = 0x14)]
    SellCargo { pet: u32, slot: u8, amount: u16, npc_unique_id: u32 },
    /// 1.696 codec 008778C0. The bag position is absolute, the pet slot is not.
    #[silkroad(value = 0x1A)]
    WithdrawPetItem { pet: u32, pet_slot: u8, inventory_slot: u8 },
    #[silkroad(value = 0x1B)]
    DepositPetItem { pet: u32, inventory_slot: u8, pet_slot: u8 },
    /// The equipment window of a fellow pet, with the codec of 0x1A and 0x1B.
    #[silkroad(value = 0x31)]
    EquipFellow { pet: u32, inventory_slot: u8, pet_slot: u8 },
    #[silkroad(value = 0x32)]
    UnequipFellow { pet: u32, pet_slot: u8, inventory_slot: u8 },
    // Guild storage. 00876440 selects the layout by operation, 00D986B0 the two windows.
    #[silkroad(value = 0x1D)]
    MoveGuild {
        source: u8,
        target: u8,
        amount: u16,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x1E)]
    DepositGuildItem {
        inventory_slot: u8,
        chest_slot: u8,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x1F)]
    WithdrawGuildItem {
        chest_slot: u8,
        inventory_slot: u8,
        npc_unique_id: u32,
    },
    #[silkroad(value = 0x20)]
    DepositGuildGold { amount: u64 },
    #[silkroad(value = 0x21)]
    WithdrawGuildGold { amount: u64 },
}

impl InventoryOperationRequest {
    /// The companion whose bag this operation touches.
    pub fn companion(&self) -> Option<u32> {
        match *self {
            Self::MovePetItem { pet, .. }
            | Self::DropPetItem { pet, .. }
            | Self::BuyCargo { pet, .. }
            | Self::SellCargo { pet, .. }
            | Self::WithdrawPetItem { pet, .. }
            | Self::DepositPetItem { pet, .. }
            | Self::EquipFellow { pet, .. }
            | Self::UnequipFellow { pet, .. } => Some(pet),
            _ => None,
        }
    }

    pub fn dropgold(amount: u64) -> Self {
        InventoryOperationRequest::DropGold { amount }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Debug)]
#[silkroad(size = 4)]
pub enum RentInfo {
    #[silkroad(value = 0)]
    Empty,
    #[silkroad(value = 1)]
    First { can_delete: u16, start: u64, end: u64 },
    #[silkroad(value = 2)]
    Second {
        can_delete: u16,
        can_recharge: u16,
        meter_rate: u32,
    },
    #[silkroad(value = 3)]
    Third {
        can_delete: u16,
        can_recharge: u16,
        start: u64,
        end: u64,
        pickup: u64,
    },
}

impl RentInfo {
    pub fn first(can_delete: u16, start: u64, end: u64) -> Self {
        RentInfo::First { can_delete, start, end }
    }

    pub fn second(can_delete: u16, can_recharge: u16, meter_rate: u32) -> Self {
        RentInfo::Second {
            can_delete,
            can_recharge,
            meter_rate,
        }
    }

    pub fn third(can_delete: u16, can_recharge: u16, start: u64, end: u64, pickup: u64) -> Self {
        RentInfo::Third {
            can_delete,
            can_recharge,
            start,
            end,
            pickup,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, ByteSize, Debug)]
pub struct ItemInfo {
    pub rent: RentInfo,
    pub content: ItemContentData,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct ItemPickupData {
    slot: u8,
    #[silkroad(when = "slot == 0xFE")]
    gold: Option<u32>,
    #[silkroad(when = "slot < 0xFE")]
    item: Option<ItemInfo>,
}

impl ItemPickupData {
    pub fn gold(amount: u32) -> Self {
        ItemPickupData {
            slot: 0xFE,
            gold: Some(amount),
            item: None,
        }
    }

    pub fn item(slot: u8, rent: RentInfo, content: ItemContentData) -> Self {
        ItemPickupData {
            slot,
            gold: None,
            item: Some(ItemInfo { rent, content }),
        }
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct ItemAddData {
    slot: u8,
    unknown: u8,
    #[silkroad(when = "slot == 0xFE")]
    gold: Option<u32>,
    #[silkroad(when = "slot < 0xFE")]
    item: Option<ItemInfo>,
}

/// Each supplementary B034 row carries its operation byte, two absolute
/// positions and the overlap count. There is no nested list on the row.
#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Debug, PartialEq, Eq)]
pub enum AdditionalMove {
    #[silkroad(value = 0x00)]
    Slots { source: u8, target: u8, amount: u16 },
    /// Clothes that leave the avatar window together with the main item.
    /// 00D9D448 allows only operations 00 and 23 in this list.
    #[silkroad(value = 0x23)]
    UnequipAvatar { avatar: u8, bag: u8, amount: u16 },
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub enum InventoryOperationResponseData {
    #[silkroad(value = 0x23)]
    UnequipAvatar { avatar: u8, bag: u8, amount: u16, additional: Vec<AdditionalMove> },
    #[silkroad(value = 0x24)]
    EquipAvatar { bag: u8, avatar: u8, amount: u16, additional: Vec<AdditionalMove> },
    /// No further rows follow these two (008782C0).
    #[silkroad(value = 0x2F)]
    EquipJob { bag: u8, cell: u8, amount: u16 },
    #[silkroad(value = 0x30)]
    UnequipJob { cell: u8, bag: u8, amount: u16 },
    #[silkroad(value = 0x00)]
    UpdateSlots {
        source_slot: u8,
        target_slot: u8,
        amount: u16,
        additional: Vec<AdditionalMove>,
    },
    #[silkroad(value = 0x01)]
    MoveChest {
        source_slot: u8,
        target_slot: u8,
        amount: u16,
    },
    #[silkroad(value = 0x02)]
    DepositItem {
        inventory_slot: u8,
        chest_slot: u8,
    },
    #[silkroad(value = 0x03)]
    WithdrawItem {
        chest_slot: u8,
        inventory_slot: u8,
    },
    // Guild storage uses the same layouts as personal storage: 008776C0, 008775F0 and 00877530.
    #[silkroad(value = 0x1D)]
    MoveGuild {
        source_slot: u8,
        target_slot: u8,
        amount: u16,
    },
    #[silkroad(value = 0x1E)]
    DepositGuildItem { inventory_slot: u8, chest_slot: u8 },
    #[silkroad(value = 0x1F)]
    WithdrawGuildItem { chest_slot: u8, inventory_slot: u8 },
    #[silkroad(value = 0x20)]
    DepositGuildGold { amount: u64 },
    #[silkroad(value = 0x21)]
    WithdrawGuildGold { amount: u64 },
    #[silkroad(value = 0x04)]
    OfferItem { inventory_slot: u8, trade_slot: u8 },
    #[silkroad(value = 0x05)]
    RemoveOffer { trade_slot: u8 },
    #[silkroad(value = 0x0D)]
    OfferGold { amount: u64 },
    #[silkroad(value = 0x0A)]
    DropGold { amount: u64 },
    #[silkroad(value = 0x0B)]
    WithdrawGold { amount: u64 },
    #[silkroad(value = 0x0C)]
    DepositGold { amount: u64 },
    #[silkroad(value = 0x06)]
    PickupItem(ItemPickupData),
    // 1.696 00876440 -> 008779A0. 00D98C30 selects the trade inventory (CD).
    #[cfg(feature = "v657")]
    #[silkroad(value = 0x36)]
    PickupSpecialty { slot: u8, item: ItemInfo },
    // 1.696: 00876440 -> 00877140 reads slot and reason. 00D986B0 routes
    // 33 from CD to 03 (00DB2EF2 clears the sack slot, not the backpack).
    #[cfg(feature = "v657")]
    #[silkroad(value = 0x33)]
    RemoveSpecialty { slot: u8, reason: u8 },
    #[silkroad(value = 0x07)]
    DropItem { slot: u8 },
    #[silkroad(value = 0x08)]
    BuyItem {
        tab: u8,
        slot: u8,
        // Absolute stack size for a variable consumable, package count otherwise.
        amount: u16,
        destinations: Vec<u8>,
        // 1.696 reads one rent record per destination, after the complete slot list.
        #[silkroad(list_type = "calculated", calculate = "destinations.len()")]
        rent_info: Vec<RentInfo>,
    },
    #[silkroad(value = 0x09)]
    SellItem {
        slot: u8,
        amount: u16,
        npc_unique_id: u32,
        buyback_slot: u8,
    },
    #[silkroad(value = 0x22)]
    Buyback { destination: u8, index: u8, amount: u16 },
    #[silkroad(value = 0x0e)]
    AddedByServer(ItemAddData),
    #[silkroad(value = 0x0f)]
    RemovedByServer {
        slot: u8,
        #[cfg(feature = "v657")]
        reason: u8,
    },
    #[silkroad(value = 0x10)]
    MovePetItem { pet: u32, source: u8, target: u8, amount: u16 },
    /// The item carries the final count of its pet slot.
    #[silkroad(value = 0x11)]
    PetPickup { pet: u32, slot: u8, item: ItemInfo },
    #[silkroad(value = 0x12)]
    DropPetItem { pet: u32, slot: u8 },
    /// Like `BuyItem`: `amount` is the final count of the one slot, and every
    /// destination has a rent record (00DB0143, 01063120).
    #[silkroad(value = 0x13)]
    BuyCargo {
        pet: u32,
        tab: u8,
        slot: u8,
        amount: u16,
        destinations: Vec<u8>,
        #[silkroad(list_type = "calculated", calculate = "destinations.len()")]
        rent_info: Vec<RentInfo>,
    },
    /// The client takes `amount` away and does not use the last byte here.
    #[silkroad(value = 0x14)]
    SellCargo { pet: u32, slot: u8, amount: u16, npc_unique_id: u32, buyback_slot: u8 },
    #[silkroad(value = 0x1A)]
    WithdrawPetItem { pet: u32, pet_slot: u8, inventory_slot: u8 },
    #[silkroad(value = 0x1B)]
    DepositPetItem { pet: u32, inventory_slot: u8, pet_slot: u8 },
    #[silkroad(value = 0x31)]
    EquipFellow { pet: u32, inventory_slot: u8, pet_slot: u8 },
    #[silkroad(value = 0x32)]
    UnequipFellow { pet: u32, pet_slot: u8, inventory_slot: u8 },
    /// Collected by the pet, received by the player. Gold always goes this way.
    #[silkroad(value = 0x1C)]
    PetPickupForOwner { pet: u32, received: ItemPickupData },
}

impl InventoryOperationResponseData {
    pub fn dropgold(amount: u64) -> Self {
        InventoryOperationResponseData::DropGold { amount }
    }

    pub fn pickupitem(item: ItemPickupData) -> Self {
        InventoryOperationResponseData::PickupItem(item)
    }

    pub fn buy_item(tab: u8, slot: u8, amount: u16, destinations: Vec<u8>) -> Self {
        InventoryOperationResponseData::BuyItem {
            tab,
            slot,
            amount,
            rent_info: vec![RentInfo::Empty; destinations.len()],
            destinations,
        }
    }

    pub fn sell_item(slot: u8, amount: u16, npc_unique_id: u32, buyback_slot: u8) -> Self {
        InventoryOperationResponseData::SellItem {
            slot,
            amount,
            npc_unique_id,
            buyback_slot,
        }
    }

    pub fn move_item(source: u8, dest: u8, amount: u16) -> Self {
        InventoryOperationResponseData::UpdateSlots {
            source_slot: source,
            target_slot: dest,
            amount,
            additional: Vec::new(),
        }
    }
}

#[derive(Clone, Eq, PartialEq, Copy, Serialize, ByteSize, Deserialize, Debug)]
#[silkroad(size = 2)]
pub enum ConsignmentErrorCode {
    #[silkroad(value = 0x700D)]
    NotEnoughGold,
    #[silkroad(value = 0x701B)]
    ListUnavailable,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub enum ConsignmentResult {
    #[silkroad(value = 1)]
    Success { items: Vec<ConsignmentItem> },
    #[silkroad(value = 2)]
    Failure { code: ConsignmentErrorCode },
}

impl ConsignmentResult {
    pub fn success(items: Vec<ConsignmentItem>) -> Self {
        ConsignmentResult::Success { items }
    }

    pub fn error(code: ConsignmentErrorCode) -> Self {
        ConsignmentResult::Failure { code }
    }
}

// iSRO 1.696 at 0x01062B49 reads one state byte for a pet scroll in a bag.
// Every other state is followed by the record of the pet.
#[cfg(feature = "v657")]
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub enum PetScrollState {
    #[silkroad(value = 1)]
    Unused,
    #[silkroad(value = 2)]
    Summoned(PetScrollRecord),
    #[silkroad(value = 3)]
    Dismissed(PetScrollRecord),
    /// Only a scroll in this state accepts a revival item.
    #[silkroad(value = 4)]
    Dead(PetScrollRecord),
}

/// The record of a companion. The client branches on the type of `model`: a
/// transport has nothing more, an attack or fellow pet shows its level and a
/// pickup pet the time that is left.
#[cfg(feature = "v657")]
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct PetScrollRecord {
    pub model: u32,
    #[silkroad(when = "crate::spawn::is_named_companion_ref(model)")]
    pub name: Option<String>,
    #[silkroad(when = "crate::spawn::is_fighting_pet_ref(model)")]
    pub level: Option<u8>,
    #[silkroad(when = "crate::spawn::is_ability_pet_ref(model)")]
    pub remaining_seconds: Option<u32>,
    /// Number of timed job entries that follow. The server has none.
    #[silkroad(when = "crate::spawn::is_named_companion_ref(model)")]
    pub timed_jobs: Option<u8>,
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct MagicPopPrize {
    pub item_id: u32,
    pub quantity: u32,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct ItemContentData {
    pub res_id: u32,
    #[silkroad(when = "crate::runtime::is_equipment_id(res_id)")]
    pub equipment_data: Option<EquipmentItemContentData>,
    #[cfg(feature = "v657")]
    #[silkroad(when = "crate::spawn::is_pet_scroll_ref(res_id)")]
    pub pet_state: Option<PetScrollState>,
    /// The monster in a Death Essence. It stands in place of the count (0106291B).
    #[cfg(feature = "v657")]
    #[silkroad(when = "crate::spawn::is_essence_ref(res_id)")]
    pub essence_of: Option<u32>,
    #[silkroad(when = "!crate::runtime::is_equipment_id(res_id) && !crate::spawn::is_pet_scroll_ref(res_id) && !crate::spawn::is_essence_ref(res_id)")]
    pub expendable_data: Option<ExpendableItemContentData>,
    // 01062665 reads the count, 0106267E the name of the owner.
    #[cfg(feature = "v657")]
    #[silkroad(when = "crate::spawn::is_trade_goods_ref(res_id)")]
    pub trade_owner: Option<String>,
    // v1.696 item reader 0x10627A6..0x1062859 consumes a raw byte
    // after the u16 count for attribute and magic stones only.
    #[cfg(feature = "v657")]
    #[silkroad(when = "crate::runtime::is_stone_id(res_id)")]
    pub stone_assimilation: Option<u8>,
    // 010628B0 -> 01062160 reads two more DWORDs after the stack count.
    // Omitting them shifts the next slot or the character's skill list.
    #[cfg(feature = "v657")]
    #[silkroad(when = "crate::spawn::is_magic_pop_result(res_id)")]
    pub magic_pop_prize: Option<MagicPopPrize>,
}

impl ItemContentData {
    pub fn new_equipment(res_id: u32, equipment: EquipmentItemContentData) -> Self {
        ItemContentData {
            res_id,
            equipment_data: Some(equipment),
            #[cfg(feature = "v657")]
            pet_state: None,
            #[cfg(feature = "v657")]
            essence_of: None,
            expendable_data: None,
            #[cfg(feature = "v657")]
            trade_owner: None,
            #[cfg(feature = "v657")]
            stone_assimilation: None,
            #[cfg(feature = "v657")]
            magic_pop_prize: None,
        }
    }

    pub fn new_expendable(res_id: u32, expendable: ExpendableItemContentData) -> Self {
        let pet = crate::spawn::is_pet_scroll_ref(res_id);
        let essence = crate::spawn::is_essence_ref(res_id);
        ItemContentData {
            res_id,
            equipment_data: None,
            #[cfg(feature = "v657")]
            pet_state: pet.then_some(PetScrollState::Unused),
            #[cfg(feature = "v657")]
            essence_of: essence.then_some(0),
            expendable_data: (!pet && !essence).then_some(expendable),
            #[cfg(feature = "v657")]
            trade_owner: crate::spawn::is_trade_goods_ref(res_id).then(String::new),
            #[cfg(feature = "v657")]
            stone_assimilation: crate::runtime::is_stone_id(res_id).then_some(0),
            #[cfg(feature = "v657")]
            magic_pop_prize: crate::spawn::is_magic_pop_result(res_id)
                .then_some(MagicPopPrize { item_id: res_id, quantity: 1 }),
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct EquipmentItemContentData {
    #[cfg(feature = "v657")]
    pub data64: u64,
    pub plus_level: u8,
    pub variance: u64,
    pub durability: u32,
    pub magic: Vec<InventoryItemMagicData>,
    pub bindings_1: InventoryItemBindingData,
    pub bindings_2: InventoryItemBindingData,
    pub bindings_3: InventoryItemBindingData,
    pub bindings_4: InventoryItemBindingData,
}

impl EquipmentItemContentData {
    pub fn new(
        plus_level: u8,
        variance: u64,
        durability: u32,
        magic: Vec<InventoryItemMagicData>,
        bindings_1: InventoryItemBindingData,
        bindings_2: InventoryItemBindingData,
        bindings_3: InventoryItemBindingData,
        bindings_4: InventoryItemBindingData,
    ) -> Self {
        Self {
            #[cfg(feature = "v657")]
            data64: 0,
            plus_level,
            variance,
            durability,
            magic,
            bindings_1,
            bindings_2,
            bindings_3,
            bindings_4,
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct ExpendableItemContentData {
    pub stack_size: u16,
}

impl ExpendableItemContentData {
    pub fn new(stack_size: u16) -> Self {
        ExpendableItemContentData { stack_size }
    }
}

#[derive(Copy, Clone, Serialize, ByteSize, Deserialize, Debug)]
#[silkroad(size = 2)]
pub enum InventoryOperationError {
    #[silkroad(value = 0x18D3)]
    BuybackUnavailable,
    #[silkroad(value = 0x03)]
    InvalidTarget,
    #[silkroad(value = 0x1807)]
    InventoryFull,
    #[silkroad(value = 0x1808)]
    SomethingMallLevelLimit,
    // ??? TODO
    #[silkroad(value = 0x180B)]
    CannotBeStored,
    #[silkroad(value = 0x180E)]
    EquipItemErr,
    // ??? TODO
    #[silkroad(value = 0x180F)]
    NotEnoughGold,
    #[silkroad(value = 0x1810)]
    TooLowLevel,
    #[silkroad(value = 0x1812)]
    LockedByOthers,
    #[silkroad(value = 0x1816)]
    DifferentSex,
    #[silkroad(value = 0x181E)]
    Busy,
    #[silkroad(value = 0x1821)]
    TradeOfferFull,
    #[silkroad(value = 0x1822)]
    TradeInventoryFull,
    #[silkroad(value = 0x1823)]
    TradeItemMissing,
    #[silkroad(value = 0x1826)]
    Timeout,
    #[silkroad(value = 0x182B)]
    ExchangeCancelled,
    #[silkroad(value = 0x182F)]
    DifferentRegion,
    #[silkroad(value = 0x1830)]
    MoreStrengthRequired,
    #[silkroad(value = 0x1831)]
    MoreIntellectRequired,
    #[silkroad(value = 0x1832)]
    IncompatibleArmor,
    #[silkroad(value = 0x1837)]
    BrokenEquipment,
    #[silkroad(value = 0x1838)]
    Indisposable,
    #[silkroad(value = 0x1839)]
    CannotBePicked,
    #[silkroad(value = 0x183A)]
    CannotTrade,
    #[silkroad(value = 0x183e)]
    Unusable,
    #[silkroad(value = 0x1843)]
    InvalidStorageItem,
    #[silkroad(value = 0x1846)]
    OutfitWorn,
    /// "Cannot unarm for 20 seconds after the end of combat." (00CDE810)
    #[silkroad(value = 0x1848)]
    OutfitAfterFight,
    #[silkroad(value = 0x1870)]
    OutfitPause,
    #[silkroad(value = 0x189F)]
    OutfitNeedsAlias,
    #[silkroad(value = 0x18A0)]
    OutfitInParty,
    #[silkroad(value = 0x18A2)]
    OutfitOnlyInTown,
    #[silkroad(value = 0x18A3)]
    OutfitNotAllowed,
    /// "job level too low", 00CDF2A9.
    #[silkroad(value = 0x188F)]
    JobLevelTooLow,
    #[silkroad(value = 0x184A)]
    InsufficientCoins,
    /// "insufficient amount of honor points", 0xcdf3ed.
    #[silkroad(value = 0x18D4)]
    InsufficientHonor,
    #[silkroad(value = 0x18DC)]
    RequiresSpecialtyBag,
    #[silkroad(value = 0x1850)]
    NoTradeGoodsDealer,
    /// The outfit stays on while a transport is out.
    #[silkroad(value = 0x185A)]
    OutfitWithTransport,
    #[silkroad(value = 0x1861)]
    NoTransport,
    #[silkroad(value = 0x1865)]
    TransportTooFar,
    #[silkroad(value = 0x18B4)]
    CompanionBagFull,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB034)]
pub enum InventoryOperationResult {
    #[silkroad(value = 2)]
    Failure(InventoryOperationError),
    #[silkroad(value = 1)]
    Success(InventoryOperationResponseData),
}

impl InventoryOperationResult {
    /// 1.696 reads the slot and a second byte in 00877140. Use the neutral
    /// value for normal deductions. Reason 3 routes to an additional UI handler.
    pub fn success_remove_item(slot: u8) -> Self {
        Self::Success(InventoryOperationResponseData::RemovedByServer {
            slot,
            #[cfg(feature = "v657")]
            reason: 0,
        })
    }

    pub fn success_gain_gold(amount: u32) -> Self {
        InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(ItemPickupData::gold(amount)))
    }

    pub fn success_gain_item(slot: u8, content: ItemContentData) -> Self {
        InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(ItemPickupData::item(
            slot,
            RentInfo::Empty,
            content,
        )))
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct BagContent {
    pub size: u8,
    #[silkroad(when = "size > 0")]
    pub items: Option<BagItems>,
}

impl BagContent {
    pub fn new(size: u8, items: Vec<InventoryItemData>) -> Self {
        BagContent {
            size,
            items: Some(BagItems { inner: items }),
        }
    }

    pub fn empty() -> Self {
        BagContent { size: 0, items: None }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct BagItems {
    pub inner: Vec<InventoryItemData>,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct InventoryItemData {
    pub slot: u8,
    pub rent_data: RentInfo,
    pub content_data: ItemContentData,
}

impl InventoryItemData {
    pub fn new(slot: u8, rent_data: RentInfo, content_data: ItemContentData) -> Self {
        InventoryItemData {
            slot,
            rent_data,
            content_data,
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct InventoryItemMagicData {
    pub packed: u64,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct InventoryBindingEntry {
    pub slot: u8,
    pub packed: u64,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct InventoryItemBindingData {
    pub kind: u8,
    pub entries: Vec<InventoryBindingEntry>,
}

impl InventoryItemBindingData {
    pub fn new(kind: u8, count: u8) -> Self {
        Self { kind, entries: vec![InventoryBindingEntry { slot: 0, packed: 0 }; count.into()] }
    }

    // Only open holes have entries. Zero is an empty hole.
    pub fn sockets(holes: &[i64; 3]) -> Self {
        let mut result = Self::new(1, 0);
        for (index, &word) in holes.iter().enumerate() {
            if word >= 0 {
                result.entries.push(InventoryBindingEntry { slot: index as u8, packed: word as u64 });
            }
        }
        result
    }

    // Native reader 01061B20 adds the upper word of group 2 to the base plus.
    pub fn advanced(plus: u8) -> Self {
        let mut result = Self::new(2, 0);
        if plus != 0 {
            result.entries.push(InventoryBindingEntry { slot: 0, packed: u64::from(plus) << 32 });
        }
        result
    }

    // 01061C94: levels for a while. The client adds them to the plus and counts the time itself.
    pub fn timed(levels: u8, seconds: u32) -> Self {
        let mut result = Self::new(3, 0);
        result.entries.push(InventoryBindingEntry {
            slot: 0,
            packed: (u64::from(seconds) << 32) | (u64::from(levels) << 16),
        });
        result
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
#[silkroad(after_deserialize = "note_job_outfit")]
pub struct CharacterSpawnEquipmentItem {
    pub item_id: u32,
    // CICUser reads a plus byte only for equipment references. Ammo in the offhand is an ID alone.
    #[silkroad(when = "crate::runtime::is_equipment_id(item_id)")]
    pub upgrade_level: Option<u8>,
}

fn note_job_outfit(item: &CharacterSpawnEquipmentItem, ctx: &SerdeContext) -> Result<(), SerializationError> {
    if crate::spawn::is_job_outfit_ref(item.item_id) {
        ctx.set(crate::community::OutfitSeen);
    }
    Ok(())
}

impl CharacterSpawnEquipmentItem {
    pub fn new(item_id: u32, upgrade_level: u8) -> Self {
        Self {
            item_id,
            upgrade_level: crate::runtime::is_equipment_id(item_id).then_some(upgrade_level),
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct CharacterSpawnItemData {
    pub item_id: u32,
    pub upgrade_level: u8,
}

impl CharacterSpawnItemData {
    pub fn new(item_id: u32, upgrade_level: u8) -> Self {
        CharacterSpawnItemData { item_id, upgrade_level }
    }
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub struct ConsignmentItem {
    pub personal_id: u32,
    pub status: u8,
    pub ref_item_id: u32,
    pub sell_count: u32,
    pub price: u64,
    pub deposit: u64,
    pub fee: u64,
    /// Seconds since 1970. 00E0300D reads eight bytes.
    pub end_date: i64,
}

impl ConsignmentItem {
    pub fn new(
        personal_id: u32,
        status: u8,
        ref_item_id: u32,
        sell_count: u32,
        price: u64,
        deposit: u64,
        fee: u64,
        end_date: i64,
    ) -> Self {
        ConsignmentItem {
            personal_id,
            status,
            ref_item_id,
            sell_count,
            price,
            deposit,
            fee,
            end_date,
        }
    }
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x750E)]
pub struct ConsignmentList;

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0xB50E)]
pub struct ConsignmentResponse {
    pub result: ConsignmentResult,
}

impl ConsignmentResponse {
    pub fn new(result: ConsignmentResult) -> Self {
        ConsignmentResponse { result }
    }

    pub fn success_empty() -> Self {
        ConsignmentResponse {
            result: ConsignmentResult::Success { items: vec![] },
        }
    }
}

#[derive(Clone, Debug, Deserialize, ByteSize, Serialize, Packet)]
#[packet(opcode = 0x7034)]
pub struct InventoryOperation {
    pub data: InventoryOperationRequest,
}

#[derive(Copy, Clone, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x755D)]
pub struct OpenItemMall;

// RustyRoad HTTPS-capable F10. Never issue checkout tickets for the stock
// HTTP request. The reply layout and the client's response handler stay B55D.
#[derive(Copy, Clone, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x75FD)]
pub struct OpenSecureMall;

#[derive(Serialize, ByteSize, Deserialize, Clone, Packet, Debug)]
#[packet(opcode = 0xB55D)]
pub struct OpenItemMallResponse(pub OpenItemMallResult);

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
pub enum OpenItemMallResult {
    #[silkroad(value = 2)]
    Failure,
    #[silkroad(value = 1)]
    Success { jid: u32, token: String },
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3536)]
pub struct CheckTradesAllowed;

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3537)]
pub enum TradesAllowedResponse {
    #[silkroad(value = 1)]
    Allowed,
    #[silkroad(value = 0)]
    Disallowed,
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x7168)]
pub struct BuybackRequest {
    pub npc_unique_id: u32,
    pub index: u8,
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0xB168)]
pub enum BuybackResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x703E)]
pub struct ItemRepairRequest {
    pub npc_unique_id: u32,
    pub repair_type: u8,
    #[silkroad(when = "(repair_type & 0x7F) == 1")]
    pub slot: Option<u8>,
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0xB03E)]
pub enum ItemRepairResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x3201)]
pub struct AmmunitionUpdate {
    pub remaining: u16,
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x3052)]
pub struct ItemDurabilityUpdate {
    pub slot: u8,
    pub durability: u32,
}

/// Native 1.696 item-use writer 00885220, consumable category 13, subtype 7.
pub const REPAIR_HAMMER_TYPE: [u8; 4] = [0x30, 0x0c, 13, 7];
pub const NOTHING_TO_REPAIR: u16 = 0x1888;

#[derive(Clone, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x704C)]
pub struct ItemUseRequest {
    pub slot: u8,
    /// The packed word of the item. Replies echo it whole, see [`Self::kind`].
    pub type_id: [u8; 4],
    pub extra: Vec<u8>,
}

impl ItemUseRequest {
    /// The type fields alone. The low four bits of the word are flags of the
    /// item (00885220), so they say nothing about its type.
    pub fn kind(&self) -> [u8; 4] {
        let [first, rest @ ..] = self.type_id;
        [first & 0xf0, rest[0], rest[1], rest[2]]
    }

    /// The client copies the whole item word, and answers repeat it.
    pub fn is_for(&self, type_id: silkroad_definitions::TypeId) -> bool {
        self.kind() == type_id.to_packed_le_bytes()
    }
}

/// iSRO 1.696 item-use suffix. The party target is followed by an inventory
/// selector and the source slot again. No coordinates come from the sender.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReverseTarget {
    Recall,
    Death,
    Location(u32),
    Party(u32),
    Saved(u8),
}

impl ReverseTarget {
    pub fn encode(self, slot: u8) -> Vec<u8> {
        match self {
            Self::Recall => vec![2],
            Self::Death => vec![3],
            Self::Location(id) => [&[7][..], &id.to_le_bytes()].concat(),
            Self::Party(uid) => [&[8][..], &uid.to_le_bytes(), &[2, slot]].concat(),
            Self::Saved(index) => vec![9, index],
        }
    }

    pub fn parse(extra: &[u8], slot: u8) -> Option<Self> {
        match extra {
            [2] => Some(Self::Recall),
            [3] => Some(Self::Death),
            [7, a, b, c, d] => Some(Self::Location(u32::from_le_bytes([*a, *b, *c, *d]))),
            [8, a, b, c, d, 2, source] if *source == slot => Some(Self::Party(u32::from_le_bytes([*a, *b, *c, *d]))),
            [9, index @ 0..=2] => Some(Self::Saved(*index)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x7600)]
pub struct ReverseList;

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x759E)]
pub struct ReverseSave { pub index: u8 }

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Debug, PartialEq)]
pub struct ReversePoint {
    pub index: u8,
    pub region: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0xB600)]
pub enum ReverseListResult {
    #[silkroad(value = 1)]
    Success { points: Vec<ReversePoint> },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0xB59E)]
pub enum ReverseSaveResult {
    #[silkroad(value = 1)]
    Success { point: ReversePoint },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

impl ByteSize for ItemUseRequest {
    fn byte_size(&self) -> usize {
        1 + 4 + self.extra.len()
    }
}

impl Serialize for ItemUseRequest {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.slot.write_to(writer, ctx)?;
        self.type_id.write_to(writer, ctx)?;
        writer.extend_from_slice(&self.extra);
        Ok(())
    }
}

impl Deserialize for ItemUseRequest {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let slot = u8::read_from(reader, ctx)?;
        let type_id = <[u8; 4]>::read_from(reader, ctx)?;
        let mut extra = Vec::new();
        let _ = reader.read_to_end(&mut extra);
        Ok(Self { slot, type_id, extra })
    }
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB04C)]
pub enum ItemUseResponse {
    #[silkroad(value = 1)]
    Success {
        slot: u8,
        remaining_amount: u16,
        type_id: [u8; 4],
    },
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x703C)]
pub struct StorageOpenRequest {
    pub npc_unique_id: u32,
    pub flag: u8,
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB03C)]
pub enum StorageOpenResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { error_code: u16 },
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x3047)]
pub struct StorageOpenBegin {
    pub gold: u64,
}

/// Complete reassembled personal storage payload read by `sro_client.exe` v1.696 (`0x00DD6E10`).
#[derive(Clone, Serialize, Deserialize, ByteSize, Debug)]
pub struct StorageDataPayload {
    pub capacity: u8,
    pub items: Vec<InventoryItemData>,
}

/// Raw chunk streamed via `0x3049` (`0x00DD6250`) between `0x3047` and `0x3048`.
#[derive(Clone, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x3049)]
pub struct StorageDataChunk {
    pub data: Vec<u8>,
}

impl StorageDataChunk {
    pub const MAX_CHUNK_BYTES: usize = 2048;

    pub fn chunks_from_payload(payload: &StorageDataPayload) -> Result<Vec<Self>, SerializationError> {
        let mut buf = bytes::BytesMut::with_capacity(payload.byte_size());
        payload.write_to(&mut buf, &SerdeContext::default())?;
        if buf.is_empty() {
            return Ok(vec![Self { data: Vec::new() }]);
        }
        Ok(buf
            .chunks(Self::MAX_CHUNK_BYTES)
            .map(|slice| Self { data: slice.to_vec() })
            .collect())
    }
}

impl ByteSize for StorageDataChunk {
    fn byte_size(&self) -> usize {
        self.data.len()
    }
}

impl Serialize for StorageDataChunk {
    fn write_to(&self, writer: &mut bytes::BytesMut, _ctx: &SerdeContext) -> Result<(), SerializationError> {
        writer.extend_from_slice(&self.data);
        Ok(())
    }
}

impl Deserialize for StorageDataChunk {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        _ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let mut data = Vec::new();
        let _ = reader.read_to_end(&mut data);
        Ok(Self { data })
    }
}

#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x3048)]
pub struct StorageOpenEnd;

/// The owner lock of an item on the ground ends (`0x00DDCEA0`). Its name takes
/// the color of an item for everybody. The client ignores an item that it does not see.
#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x304D)]
pub struct GroundItemUnlocked {
    pub unique_id: u32,
}

/// Verified in `sro_client.exe` v1.696 (`0x00DDC550`):
/// `storage_kind == 1` expands inventory (`new_capacity - 17` bag slots),
/// `storage_kind == 2` expands personal chest (`new_capacity` chest slots).
#[derive(Clone, Copy, Deserialize, ByteSize, Serialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x3092)]
pub struct StorageExpansionUpdate {
    pub storage_kind: u8,
    pub new_capacity: u8,
}

pub trait InventoryPacketRegistryExt {
    fn register_inventory_packets(self) -> Self;
}

impl InventoryPacketRegistryExt for PacketRegistryBuilder {
    fn register_inventory_packets(self) -> Self {
        self.register::<OpenItemMall>()
            .register::<OpenSecureMall>()
            .register::<InventoryOperation>()
            .register::<ConsignmentList>()
            .register::<OpenItemMallResponse>()
            .register::<ConsignmentResponse>()
            .register::<InventoryOperationResult>()
            .register::<CheckTradesAllowed>()
            .register::<TradesAllowedResponse>()
            .register::<crate::alchemy::ReinforceRequest>()
            .register::<crate::alchemy::ReinforceResponse>()
            .register::<crate::alchemy::StoneRequest>()
            .register::<crate::alchemy::StoneResponse>()
            .register::<crate::alchemy::ProcessRequest>()
            .register::<crate::alchemy::ProcessResponse>()
            .register::<crate::alchemy::DismantleRequest>()
            .register::<crate::alchemy::SocketRequest>()
            .register::<crate::alchemy::UpgradeRequest>()
            .register::<crate::alchemy::DismantleResponse>()
            .register::<crate::alchemy::SocketResponse>()
            .register::<crate::alchemy::UpgradeResponse>()
            .register::<BuybackRequest>()
            .register::<BuybackResponse>()
            .register::<ItemRepairRequest>()
            .register::<ItemRepairResponse>()
            .register::<ItemDurabilityUpdate>()
            .register::<AmmunitionUpdate>()
            .register::<ItemUseRequest>()
            .register::<ReverseList>()
            .register::<ReverseListResult>()
            .register::<ReverseSave>()
            .register::<ReverseSaveResult>()
            .register::<ItemUseResponse>()
            .register::<StorageOpenRequest>()
            .register::<StorageOpenResponse>()
            .register::<StorageOpenBegin>()
            .register::<StorageDataChunk>()
            .register::<StorageOpenEnd>()
            .register::<GroundItemUnlocked>()
            .register::<StorageExpansionUpdate>()
    }
}

#[cfg(all(test, feature = "v657"))]
mod tests {
    use super::*;

    #[test]
    fn magic_pop_result_preserves_the_next_login_field() {
        crate::spawn::tests::ensure_test_ref_ids();
        let ctx = SerdeContext::default();
        for (id, prize) in [(9238, None), (35511, None), (9239, Some(41742u32)), (9240, Some(40978))] {
            let mut item = ItemContentData::new_expendable(id, ExpendableItemContentData::new(1));
            let mut expected = id.to_le_bytes().to_vec();
            expected.extend(1u16.to_le_bytes());
            if let Some(item_id) = prize {
                item.magic_pop_prize.as_mut().unwrap().item_id = item_id;
                expected.extend(item_id.to_le_bytes());
                expected.extend(1u32.to_le_bytes());
            }
            let mut wire = bytes::BytesMut::new();
            item.write_to(&mut wire, &ctx).unwrap();
            assert_eq!(&wire[..], expected.as_slice());
            assert_eq!(item.byte_size(), expected.len());
            if prize.is_some() {
                assert!(ItemContentData::read_from(&mut &wire[..6], &ctx).is_err());
            }
            wire.extend_from_slice(&[0x11, 0, 1, 0xff]);
            let mut rest = &wire[..];
            let decoded = ItemContentData::read_from(&mut rest, &ctx).unwrap();
            assert_eq!(decoded.magic_pop_prize, item.magic_pop_prize);
            assert_eq!(rest, &[0x11, 0, 1, 0xff]);
        }
    }

    #[test]
    fn specialty_removal_uses_the_trade_inventory_and_a_reason() {
        let ctx = SerdeContext::default();
        let packet = InventoryOperationResult::Success(
            InventoryOperationResponseData::RemoveSpecialty { slot: 1, reason: 0 },
        );
        let mut wire = bytes::BytesMut::new();
        packet.write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], &[1, 0x33, 1, 0]);
        assert_eq!(packet.byte_size(), wire.len());
        assert!(InventoryOperationResult::read_from(&mut &wire[..3], &ctx).is_err());
        let mut rest = &wire[..];
        assert!(matches!(InventoryOperationResult::read_from(&mut rest, &ctx).unwrap(),
            InventoryOperationResult::Success(InventoryOperationResponseData::RemoveSpecialty { slot: 1, reason: 0 })));
        assert!(rest.is_empty());
    }

    #[test]
    fn server_removal_includes_the_native_reason_byte() {
        let ctx = SerdeContext::default();
        let result = InventoryOperationResult::success_remove_item(17);
        let mut wire = bytes::BytesMut::new();
        result.write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], &[1, 0x0f, 17, 0]);
        assert_eq!(result.byte_size(), wire.len());
        assert!(InventoryOperationResult::read_from(&mut &wire[..3], &ctx).is_err());
        wire[3] = 3;
        let mut rest = &wire[..];
        assert!(matches!(InventoryOperationResult::read_from(&mut rest, &ctx).unwrap(),
            InventoryOperationResult::Success(InventoryOperationResponseData::RemovedByServer {
                slot: 17, reason: 3,
            })));
        assert!(rest.is_empty());
    }

    #[test]
    #[cfg(feature = "v657")]
    fn stone_before_bag_headers_keeps_skill_data_aligned() {
        use silkroad_definitions::type_id::TypeId;
        crate::runtime::initialize_stone_ids([
            (6907, TypeId(3, 3, 11, 2)), (6906, TypeId(3, 3, 11, 1)),
            (7101, TypeId(3, 3, 11, 4)), (7100, TypeId(3, 3, 13, 1)),
        ].into_iter());
        for (id, stone) in [(6907u32, true), (6906, true), (7101, false), (7100, false)] {
            let item = ItemContentData::new_expendable(id, ExpendableItemContentData::new(1));
            let mut wire = bytes::BytesMut::new();
            item.write_to(&mut wire, &SerdeContext::default()).unwrap();
            let mut expected = id.to_le_bytes().to_vec();
            expected.extend([1, 0]);
            if stone { expected.push(0); }
            assert_eq!(&wire[..], expected.as_slice());
            assert_eq!(item.byte_size(), expected.len());
            if stone { wire[6] = 25; }
            let tail = [5, 0, 0, 0, 11, 0, 0, 1, 3, 1, 0, 0, 20, 2, 1, 1, 183, 3, 0, 0, 1, 2];
            wire.extend_from_slice(&tail);
            let mut input = &wire[..];
            let decoded = ItemContentData::read_from(&mut input, &SerdeContext::default()).unwrap();
            assert_eq!(decoded.stone_assimilation, stone.then_some(25));
            assert_eq!(input, tail);
        }
    }

    #[test]
    fn reverse_scroll_targets_and_saved_point_layout() {
        use ReverseTarget::*;
        for target in [Recall, Death, Location(26), Party(0x12345678), Saved(2)] {
            assert_eq!(ReverseTarget::parse(&target.encode(21), 21), Some(target));
        }
        assert_eq!(Party(0x12345678).encode(21), [8, 0x78, 0x56, 0x34, 0x12, 2, 21]);
        for invalid in [&[][..], &[2, 0], &[7], &[8, 1, 2, 3, 4, 2, 19], &[9, 3], &[0]] {
            assert_eq!(ReverseTarget::parse(invalid, 21), None);
        }
        let point = ReversePoint { index: 1, region: 0x6420, x: 1., y: 2., z: 3. };
        let mut bytes = bytes::BytesMut::new();
        let ctx = SerdeContext::default();
        ReverseListResult::Success { points: vec![point] }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.len(), 17);
        assert_eq!(&bytes[..5], &[1, 1, 1, 0x20, 0x64]);
        bytes.clear();
        ReverseSaveResult::Success { point }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.len(), 16);
        assert_eq!(&bytes[..4], &[1, 1, 0x20, 0x64]);
    }

    #[test]
    fn public_drop_is_one_slot_in_both_directions() {
        let ctx = SerdeContext::default();
        let mut wire = bytes::BytesMut::new();
        InventoryOperation { data: InventoryOperationRequest::DropItem { slot: 17 } }.write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], &[7, 17]);
        let request = InventoryOperation::read_from(&mut &wire[..], &ctx).unwrap();
        assert!(matches!(request.data, InventoryOperationRequest::DropItem { slot: 17 }));
        wire.clear();
        InventoryOperationResult::Success(InventoryOperationResponseData::DropItem { slot: 17 })
            .write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], &[1, 7, 17]);
        assert!(matches!(InventoryOperationResult::read_from(&mut &wire[..], &ctx).unwrap(),
            InventoryOperationResult::Success(InventoryOperationResponseData::DropItem { slot: 17 })));
    }

    #[test]
    fn read_token_dealer_purchase() {
        let ctx = SerdeContext::default();
        let wire = [0x2B, 9, 0, 1, 0, 0x34, 0x12, 0, 0];
        let mut input = &wire[..];
        let request = InventoryOperationRequest::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        assert!(matches!(request, InventoryOperationRequest::BuyWithTokens {
            tab: 9, slot: 0, amount: 1, npc_unique_id: 0x1234
        }));
        let mut encoded = bytes::BytesMut::new();
        request.write_to(&mut encoded, &ctx).unwrap();
        assert_eq!(&encoded[..], &wire);
        assert!(InventoryOperationRequest::read_from(&mut &wire[..8], &ctx).is_err());
    }

    #[test]
    fn test_buy_item_request_roundtrip() {
        let req = InventoryOperationRequest::BuyItem {
            tab: 0,
            slot: 9,
            amount: 1,
            npc_unique_id: 151,
        };
        let mut wire = bytes::BytesMut::new();
        req.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[0x08, 0x00, 0x09, 0x01, 0x00, 151, 0, 0, 0]);
        let mut slice: &[u8] = &wire[..];
        let decoded = InventoryOperationRequest::read_from(&mut slice, &SerdeContext::default()).unwrap();
        match decoded {
            InventoryOperationRequest::BuyItem { tab, slot, amount, npc_unique_id } => {
                assert_eq!(tab, 0);
                assert_eq!(slot, 9);
                assert_eq!(amount, 1);
                assert_eq!(npc_unique_id, 151);
            }
            _ => panic!("Expected BuyItem"),
        }
    }

    #[test]
    fn buy_item_fixed_packages_each_have_a_rent_record() {
        let result = InventoryOperationResult::Success(InventoryOperationResponseData::buy_item(1, 4, 2, vec![17, 20]));
        let mut bytes = bytes::BytesMut::new();
        let ctx = SerdeContext::default();
        result.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[1, 8, 1, 4, 2, 0, 2, 17, 20, 0, 0, 0, 0, 0, 0, 0, 0]);
        let mut short = &bytes[..13];
        assert!(InventoryOperationResult::read_from(&mut short, &ctx).is_err());
        let mut all = &bytes[..];
        let decoded = InventoryOperationResult::read_from(&mut all, &ctx).unwrap();
        assert!(all.is_empty());
        assert!(matches!(decoded, InventoryOperationResult::Success(
            InventoryOperationResponseData::BuyItem { destinations, rent_info, .. }
        ) if destinations == [17, 20] && matches!(rent_info.as_slice(), [RentInfo::Empty, RentInfo::Empty])));
    }

    #[test]
    fn test_buy_item_response_roundtrip() {
        let resp = InventoryOperationResult::Success(InventoryOperationResponseData::buy_item(0, 9, 1, vec![17]));
        let mut wire = bytes::BytesMut::new();
        resp.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[0x01, 0x08, 0x00, 0x09, 0x01, 0x00, 0x01, 17, 0, 0, 0, 0]);
        let mut slice: &[u8] = &wire[..];
        let decoded = InventoryOperationResult::read_from(&mut slice, &SerdeContext::default()).unwrap();
        match decoded {
            InventoryOperationResult::Success(InventoryOperationResponseData::BuyItem {
                tab,
                slot,
                amount,
                destinations,
                rent_info,
            }) => {
                assert_eq!(tab, 0);
                assert_eq!(slot, 9);
                assert_eq!(amount, 1);
                assert_eq!(destinations, vec![17]);
                assert!(matches!(rent_info.as_slice(), [RentInfo::Empty]));
            }
            _ => panic!("Expected BuyItem success"),
        }
    }

    #[test]
    fn bag_split_uses_absolute_slots_and_the_confirmed_count() {
        let ctx = SerdeContext::default();
        let mut buf = bytes::BytesMut::new();
        let request = InventoryOperationRequest::Move { source: 17, target: 48, amount: 300 };
        request.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[0, 17, 48, 44, 1]);
        buf.clear();
        let reply = InventoryOperationResponseData::move_item(17, 48, 300);
        InventoryOperationResult::Success(reply).write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[1, 0, 17, 48, 44, 1, 0]);
    }

    #[test]
    fn ammunition_update_is_an_absolute_u16_including_zero() {
        let ctx = SerdeContext::default();
        for remaining in [0u16, 1, 249, 300] {
            let mut wire = bytes::BytesMut::new();
            AmmunitionUpdate { remaining }.write_to(&mut wire, &ctx).unwrap();
            assert_eq!(&wire[..], &remaining.to_le_bytes());
            let mut input = &wire[..];
            let decoded = AmmunitionUpdate::read_from(&mut input, &ctx).unwrap();
            assert_eq!(decoded.remaining, remaining);
            assert!(input.is_empty());
        }
    }

    #[test]
    fn equipment_followups_use_one_count_and_five_bytes_per_row() {
        let ctx = SerdeContext::default();
        let mut buf = bytes::BytesMut::new();
        let additional = vec![
            AdditionalMove::Slots {
                source: 7,
                target: 22,
                amount: 300,
            },
            AdditionalMove::Slots {
                source: 23,
                target: 7,
                amount: 1,
            },
        ];
        let reply = InventoryOperationResult::Success(InventoryOperationResponseData::UpdateSlots {
            source_slot: 17,
            target_slot: 6,
            amount: 1,
            additional: additional.clone(),
        });
        reply.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[1, 0, 17, 6, 1, 0, 2, 0, 7, 22, 44, 1, 0, 23, 7, 1, 0]);
        assert_eq!(reply.byte_size(), buf.len());
        let mut reader = std::io::Cursor::new(&buf[..]);
        assert!(matches!(InventoryOperationResult::read_from(&mut reader,&ctx).unwrap(),
            InventoryOperationResult::Success(InventoryOperationResponseData::UpdateSlots {
                source_slot:17, target_slot:6, amount:1, additional:rows
            }) if rows==additional
        ));
        assert_eq!(reader.position(), buf.len() as u64);
        for size in 6..buf.len() {
            assert!(InventoryOperationResult::read_from(&mut std::io::Cursor::new(&buf[..size]), &ctx).is_err());
        }
    }

    #[test]
    fn equipment_move_and_refusal_layouts() {
        let ctx = SerdeContext::default();
        let mut buf = bytes::BytesMut::new();
        let swap = InventoryOperationResponseData::move_item(11, 12, 1);
        InventoryOperationResult::Success(swap).write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[1, 0, 11, 12, 1, 0, 0]);
        use InventoryOperationError::*;
        for (reason, low) in [
            (EquipItemErr, 0x0e),
            (TooLowLevel, 0x10),
            (DifferentSex, 0x16),
            (DifferentRegion, 0x2f),
            (IncompatibleArmor, 0x32),
            (BrokenEquipment, 0x37),
        ] {
            buf.clear();
            InventoryOperationResult::Failure(reason).write_to(&mut buf, &ctx).unwrap();
            assert_eq!(&buf[..], &[2, low, 0x18]);
        }
    }

    #[test]
    fn official_buyback_and_durability_layouts() {
        let mut buf = bytes::BytesMut::new();
        let ctx = SerdeContext::default();
        BuybackRequest { npc_unique_id: 0x12345678, index: 3 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[0x78,0x56,0x34,0x12,3]);
        buf.clear();
        InventoryOperationResult::Success(InventoryOperationResponseData::Buyback {
            destination: 17, index: 3, amount: 256,
        }).write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[1,0x22,17,3,0,1]);
        buf.clear();
        BuybackResponse::Failure { error_code: 0x18d3 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[2,0xd3,0x18]);
        buf.clear();
        ItemDurabilityUpdate { slot: 6, durability: 0 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[6,0,0,0,0]);
    }

    #[test]
    fn test_item_repair_request_roundtrip() {
        let single = ItemRepairRequest {
            npc_unique_id: 151,
            repair_type: 0x81,
            slot: Some(17),
        };
        let mut wire = bytes::BytesMut::new();
        single.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[151, 0, 0, 0, 0x81, 17]);
        let mut slice: &[u8] = &wire[..];
        let decoded = ItemRepairRequest::read_from(&mut slice, &SerdeContext::default()).unwrap();
        assert_eq!(decoded.npc_unique_id, 151);
        assert_eq!(decoded.repair_type, 0x81);
        assert_eq!(decoded.slot, Some(17));

        let repair_all = ItemRepairRequest {
            npc_unique_id: 151,
            repair_type: 0x82,
            slot: None,
        };
        wire.clear();
        repair_all.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[151, 0, 0, 0, 0x82]);
        let mut slice: &[u8] = &wire[..];
        let decoded_all = ItemRepairRequest::read_from(&mut slice, &SerdeContext::default()).unwrap();
        assert_eq!(decoded_all.npc_unique_id, 151);
        assert_eq!(decoded_all.repair_type, 0x82);
        assert_eq!(decoded_all.slot, None);
    }

    #[test]
    fn target_equipment_prefix_precedes_upgrade_and_variance() {
        let equipment = EquipmentItemContentData::new(
            3,
            0x0807_0605_0403_0201,
            48,
            vec![],
            InventoryItemBindingData::new(1, 0),
            InventoryItemBindingData::new(2, 0),
            InventoryItemBindingData::new(3, 0),
            InventoryItemBindingData::new(4, 0),
        );
        let mut wire = bytes::BytesMut::new();
        equipment.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..17], &[0, 0, 0, 0, 0, 0, 0, 0, 3, 1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn portable_repair_wire() {
        let ctx = SerdeContext::default();
        let mut input = &[0x91, 0x30, 0x0c, 0x0d, 7][..];
        let req = ItemUseRequest::read_from(&mut input, &ctx).unwrap();
        assert_eq!(req.slot & 0x7f, 17);
        assert_eq!(req.type_id, REPAIR_HAMMER_TYPE);
        assert!(req.extra.is_empty());
        let mut bytes = bytes::BytesMut::new();
        ItemUseResponse::Failure { error_code: NOTHING_TO_REPAIR }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[2, 0x88, 0x18]);
        bytes.clear();
        ItemDurabilityUpdate { slot: 18, durability: 270 }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[18, 14, 1, 0, 0]);
    }

    #[test]
    fn test_item_use_request_and_response_roundtrip() {
        let req = ItemUseRequest {
            slot: 17 | 0x80,
            type_id: [3, 3, 1, 1],
            extra: vec![],
        };
        let mut wire = bytes::BytesMut::new();
        req.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[17 | 0x80, 3, 3, 1, 1]);
        let mut slice: &[u8] = &wire[..];
        let decoded = ItemUseRequest::read_from(&mut slice, &SerdeContext::default()).unwrap();
        assert_eq!(decoded, req);

        let resp = ItemUseResponse::Success {
            slot: 17,
            remaining_amount: 49,
            type_id: [3, 3, 1, 1],
        };
        wire.clear();
        resp.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[1, 17, 49, 0, 3, 3, 1, 1]);
        let mut slice: &[u8] = &wire[..];
        let decoded_resp = ItemUseResponse::read_from(&mut slice, &SerdeContext::default()).unwrap();
        assert_eq!(decoded_resp, resp);
    }

    #[test]
    fn test_storage_open_and_data_packets_roundtrip() {
        let req = StorageOpenRequest {
            npc_unique_id: 42,
            flag: 0,
        };
        let mut wire = bytes::BytesMut::new();
        req.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[42, 0, 0, 0, 0]);
        let mut slice: &[u8] = &wire[..];
        assert_eq!(StorageOpenRequest::read_from(&mut slice, &SerdeContext::default()).unwrap(), req);

        wire.clear();
        StorageOpenResponse::Success
            .write_to(&mut wire, &SerdeContext::default())
            .unwrap();
        assert_eq!(&wire[..], &[1]);

        wire.clear();
        StorageOpenBegin { gold: 0x0102_0304_0506_0708 }
            .write_to(&mut wire, &SerdeContext::default())
            .unwrap();
        assert_eq!(&wire[..], &[8, 7, 6, 5, 4, 3, 2, 1]);

        let payload = StorageDataPayload {
            capacity: 150,
            items: vec![InventoryItemData::new(
                0,
                RentInfo::Empty,
                ItemContentData::new_expendable(12, ExpendableItemContentData::new(50)),
            )],
        };
        let chunks = StorageDataChunk::chunks_from_payload(&payload).unwrap();
        assert_eq!(chunks.len(), 1);
        // [capacity=150, count=1, slot=0, rent=0u32, ref_id=12u32, stack=50u16]
        assert_eq!(&chunks[0].data[..], &[150, 1, 0, 0, 0, 0, 0, 12, 0, 0, 0, 50, 0]);

        wire.clear();
        StorageOpenEnd.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert!(wire.is_empty());

        wire.clear();
        StorageExpansionUpdate {
            storage_kind: 2,
            new_capacity: 180,
        }
        .write_to(&mut wire, &SerdeContext::default())
        .unwrap();
        assert_eq!(&wire[..], &[2, 180]);

        wire.clear();
        GroundItemUnlocked { unique_id: 0x01020304 }.write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!((<GroundItemUnlocked as Packet>::ID, &wire[..]), (0x304D, &[4, 3, 2, 1][..]));
    }

    #[test]
    fn gold_drop_uses_a_single_u64_and_no_slot_or_npc() {
        let ctx = SerdeContext::default();
        let request = [0x0a, 0x00, 0xe1, 0xf5, 0x05, 0, 0, 0, 0];
        let mut bytes = request.as_slice();
        let decoded = InventoryOperationRequest::read_from(&mut bytes, &ctx).unwrap();
        assert!(matches!(decoded, InventoryOperationRequest::DropGold { amount: GOLD_DROP_MAX }));
        assert!(bytes.is_empty());
        assert!(InventoryOperationRequest::read_from(&mut &request[..8], &ctx).is_err());
        let mut wire = bytes::BytesMut::new();
        decoded.write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], request);
        wire.clear();
        InventoryOperationResult::Success(InventoryOperationResponseData::dropgold(GOLD_DROP_MAX))
            .write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], &[1, 0x0a, 0x00, 0xe1, 0xf5, 0x05, 0, 0, 0, 0]);
        wire.clear();
        InventoryOperationResult::Failure(InventoryOperationError::NotEnoughGold)
            .write_to(&mut wire, &ctx).unwrap();
        assert_eq!(&wire[..], &[2, 0x0f, 0x18]);
    }

    #[test]
    fn test_chest_item_and_gold_operations_roundtrip() {
        let mut wire = bytes::BytesMut::new();
        let ctx = SerdeContext::default();

        // 0x01 MoveChest C->S includes npc_unique_id; S->C omits it.
        InventoryOperationRequest::MoveChest {
            source: 0,
            target: 5,
            amount: 25,
            npc_unique_id: 99,
        }
        .write_to(&mut wire, &ctx)
        .unwrap();
        assert_eq!(&wire[..], &[0x01, 0, 5, 25, 0, 99, 0, 0, 0]);

        wire.clear();
        InventoryOperationResult::Success(InventoryOperationResponseData::MoveChest {
            source_slot: 0,
            target_slot: 5,
            amount: 25,
        })
        .write_to(&mut wire, &ctx)
        .unwrap();
        assert_eq!(&wire[..], &[0x01, 0x01, 0, 5, 25, 0]);

        // 0x02 DepositItem C->S includes npc_unique_id; S->C omits it.
        wire.clear();
        InventoryOperationRequest::DepositItem {
            inventory_slot: 17,
            chest_slot: 3,
            npc_unique_id: 99,
        }
        .write_to(&mut wire, &ctx)
        .unwrap();
        assert_eq!(&wire[..], &[0x02, 17, 3, 99, 0, 0, 0]);

        wire.clear();
        InventoryOperationResult::Success(InventoryOperationResponseData::DepositItem {
            inventory_slot: 17,
            chest_slot: 3,
        })
        .write_to(&mut wire, &ctx)
        .unwrap();
        assert_eq!(&wire[..], &[0x01, 0x02, 17, 3]);

        // 0x03 WithdrawItem C->S includes npc_unique_id; S->C omits it.
        wire.clear();
        InventoryOperationRequest::WithdrawItem {
            chest_slot: 3,
            inventory_slot: 17,
            npc_unique_id: 99,
        }
        .write_to(&mut wire, &ctx)
        .unwrap();
        assert_eq!(&wire[..], &[0x03, 3, 17, 99, 0, 0, 0]);

        wire.clear();
        InventoryOperationResult::Success(InventoryOperationResponseData::WithdrawItem {
            chest_slot: 3,
            inventory_slot: 17,
        })
        .write_to(&mut wire, &ctx)
        .unwrap();
        assert_eq!(&wire[..], &[0x01, 0x03, 3, 17]);

        wire.clear();
        InventoryOperationResult::Failure(InventoryOperationError::InvalidStorageItem)
            .write_to(&mut wire, &ctx)
            .unwrap();
        assert_eq!(&wire[..], &[0x02, 0x43, 0x18]);

        // 00D43300 uses 0x0B from storage to bag, 0x0C from bag to storage.
        for (op, is_deposit) in [(0x0B, false), (0x0C, true)] {
            let request = [op, 0x88, 0x13, 0, 0, 0, 0, 0, 0];
            let mut bytes = request.as_slice();
            let decoded = InventoryOperationRequest::read_from(&mut bytes, &ctx).unwrap();
            assert!(bytes.is_empty());
            let response = match decoded {
                InventoryOperationRequest::DepositGold { amount: 5000 } if is_deposit =>
                    InventoryOperationResponseData::DepositGold { amount: 5000 },
                InventoryOperationRequest::WithdrawGold { amount: 5000 } if !is_deposit =>
                    InventoryOperationResponseData::WithdrawGold { amount: 5000 },
                _ => panic!("wrong direction for storage operation {op:x}"),
            };
            wire.clear();
            decoded.write_to(&mut wire, &ctx).unwrap();
            assert_eq!(&wire[..], request);
            wire.clear();
            InventoryOperationResult::Success(response).write_to(&mut wire, &ctx).unwrap();
            assert_eq!(&wire[..], &[1, op, 0x88, 0x13, 0, 0, 0, 0, 0, 0]);
        }
    }

    /// 00885220 writes the packed item word with its flags. This is the repair hammer in slot 17.
    #[test]
    fn an_item_use_keeps_the_flags_but_its_kind_leaves_them_out() {
        let ctx = SerdeContext::default();
        let bytes = [0x91, 0x31, 0x0c, 0x0d, 0x07];
        let request = ItemUseRequest::read_from(&mut bytes.as_slice(), &ctx).unwrap();
        assert_eq!((request.slot, request.type_id), (0x91, [0x31, 0x0c, 0x0d, 0x07]));
        assert_eq!(request.kind(), [0x30, 0x0c, 0x0d, 0x07]);
    }

    #[test]
    fn devil_avatar_moves_use_separate_bag_and_avatar_namespaces() {
        let ctx = SerdeContext::default();
        for request in [[0x24, 37, 4], [0x23, 4, 37]] {
            let mut bytes = request.as_slice();
            let decoded = InventoryOperationRequest::read_from(&mut bytes, &ctx).unwrap();
            assert!(bytes.is_empty());
            let reply = match decoded {
                InventoryOperationRequest::EquipAvatar { bag: 37, avatar: 4 } =>
                    InventoryOperationResponseData::EquipAvatar { bag: 37, avatar: 4, amount: 1, additional: vec![] },
                InventoryOperationRequest::UnequipAvatar { avatar: 4, bag: 37 } =>
                    InventoryOperationResponseData::UnequipAvatar { avatar: 4, bag: 37, amount: 1, additional: vec![] },
                _ => panic!("wrong avatar operation"),
            };
            let mut wire = bytes::BytesMut::new();
            InventoryOperationResult::Success(reply).write_to(&mut wire, &ctx).unwrap();
            assert_eq!(&wire[..], &[1, request[0], request[1], request[2], 1, 0, 0]);
        }
    }

    #[test]
    fn job_equipment_moves_carry_an_amount_and_no_rows() {
        let ctx = SerdeContext::default();
        // The amount of the request is whatever the client had in memory.
        for request in [[0x2F, 37, 6, 0xCC, 0xCC], [0x30, 6, 37, 0, 0]] {
            let mut bytes = request.as_slice();
            let decoded = InventoryOperationRequest::read_from(&mut bytes, &ctx).unwrap();
            assert!(bytes.is_empty());
            let reply = match decoded {
                InventoryOperationRequest::EquipJob { bag: 37, cell: 6, .. } =>
                    InventoryOperationResponseData::EquipJob { bag: 37, cell: 6, amount: 1 },
                InventoryOperationRequest::UnequipJob { cell: 6, bag: 37, .. } =>
                    InventoryOperationResponseData::UnequipJob { cell: 6, bag: 37, amount: 1 },
                _ => panic!("wrong job equipment operation"),
            };
            let mut wire = bytes::BytesMut::new();
            InventoryOperationResult::Success(reply).write_to(&mut wire, &ctx).unwrap();
            assert_eq!(&wire[..], &[1, request[0], request[1], request[2], 1, 0]);
        }
    }

    /// 00876120 reads a count, then the operation, both cells and an amount for each row.
    #[test]
    fn an_undressed_attachment_follows_in_the_same_reply() {
        let reply = InventoryOperationResponseData::UnequipAvatar {
            avatar: 1,
            bag: 17,
            amount: 1,
            additional: vec![AdditionalMove::UnequipAvatar { avatar: 2, bag: 18, amount: 1 }],
        };
        let mut wire = bytes::BytesMut::new();
        InventoryOperationResult::Success(reply).write_to(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!(&wire[..], &[1, 0x23, 1, 17, 1, 0, 1, 0x23, 2, 18, 1, 0]);
    }
}
