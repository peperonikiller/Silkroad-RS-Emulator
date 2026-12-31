//! Native 1.696 pet messages. Every layout was read from the client code named
//! next to it. See docs/systems/companions.md for what is still missing.
use crate::inventory::{InventoryItemBindingData, PetScrollRecord, PetScrollState};
use crate::mounts::{CompanionRequest, CompanionResponse, DismissPet, DismissPetResult, RidingInfo};
use crate::spawn::{is_ability_pet_ref, is_named_companion_ref};
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// Largest pet bag that the server creates: five pages of 28.
pub const PET_BAG_PAGE: u8 = 28;

/// 00AC7FB8 calls 00D43260 for kind 5. No target ID follows.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x725A)]
pub struct DismissMercenaries;

/// 00DE6CF0 stops after success. Other results carry a two-byte error.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB25A)]
pub enum DismissMercenariesReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(u16),
}

/// 1.696 handler 00DC3430. Each value is gold per unit, before fortress tax.
/// The client updates entries by item ID, with no town or percentage on the wire.
#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x30E3)]
pub struct SpecialtyQuotes {
    #[silkroad(size = 1)]
    pub quotes: Vec<SpecialtyQuote>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize)]
pub struct SpecialtyQuote {
    pub item_id: u32,
    pub unit_gold: u32,
}

/// 00DD3CD0. Operation 6 stops the client.
#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x30C9)]
pub struct CompanionUpdate {
    pub companion: u32,
    pub change: CompanionChange,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub enum CompanionChange {
    /// Ignored by the client when it does not know the companion.
    #[silkroad(value = 1)]
    Removed,
    /// Every slot of the window again, as in 30C8.
    #[silkroad(value = 2)]
    Slots { size: u8, items: crate::mounts::PetBagItems },
    /// Attack pets only (00755440). The client adds the amount to the pet and
    /// raises its level by itself. It stops on an amount of zero. `source` is
    /// the monster over which the gain appears, or zero.
    #[silkroad(value = 3)]
    Experience { amount: i64, source: u32 },
    /// Attack and fellow pets (00755860).
    #[silkroad(value = 4)]
    Hunger(u32),
    #[silkroad(value = 5)]
    Renamed(String),
    /// Fellow pets: experience as in 3 and experience for skill points. The low
    /// 16 bits of the second join the remainder, `stored_sp` is the new total.
    /// The client stops on an amount of zero.
    #[silkroad(value = 8)]
    Growth { amount: i64, skill_amount: i64, stored_sp: u32, source: u32 },
    /// Fellow pets only: the maximum of the health.
    #[silkroad(value = 9)]
    MaxHealth(u32),
    /// A grown pet has another model (00DD45E0, value 7 is entry 6 of the table at 00DD4810).
    #[silkroad(value = 7)]
    Model(u32),
}

/// Drag the transport onto a shop (00D3BFC1). The native action sends mode 3.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0x70C7)]
pub struct SellTransport {
    pub npc: u32,
    pub mode: u8,
}

/// Reader 00DD4B60 consumes a padding byte on success.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[packet(opcode = 0xB0C7)]
pub enum SellTransportReply {
    #[silkroad(value = 1)]
    Success(u8),
    #[silkroad(value = 2)]
    Refused(u16),
}

/// Send a horse or a transport away (sender 00D3E1F0, called by the pet window
/// at 00AC7F89 and 00AC7ED7 and by its question at 0087BED2).
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x70C6)]
pub struct PetReleaseRequest {
    pub pet: u32,
}

/// 00DD78F0.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB0C6)]
pub enum PetReleaseResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// Sender 00E587D0. The new name arrives through 30C9 operation 5.
#[derive(Clone, Debug, Packet, Serialize, ByteSize)]
#[packet(opcode = 0x7117)]
pub struct PetRenameRequest {
    pub pet: u32,
    pub name: String,
}
crate::typed_text::read_typed!(PetRenameRequest { pet: u32, name: TypedText });

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB117)]
pub enum PetRenameResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// `kind` of 7420 for the pickup window. The client stops if a reply names
/// this kind for any other companion type.
pub const PICKUP_SETTINGS: u8 = 2;
/// `kind` of 7420 for the command window (00AC7440). The client stops if a reply
/// names it for a companion without that window (00754B50).
pub const COMMAND_SETTINGS: u8 = 1;

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7420)]
pub struct PetSettingsRequest {
    pub pet: u32,
    pub kind: u8,
    pub settings: u32,
}

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB420)]
pub enum PetSettingsResponse {
    #[silkroad(value = 1)]
    Success { pet: u32, kind: u8, settings: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// 3040 changes single fields of one bag item (00DC34C0). `flags` names the
/// fields that follow, from the lowest flag up. The registry has one encoder for
/// each opcode, so every use of 3040 has to be a constructor of this type.
#[derive(Clone, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x3040)]
pub struct BagItemUpdate {
    kind: u8,
    pub slot: u8,
    flags: u16,
    /// The item becomes another one and keeps the rest of its record (00DC39B2).
    #[silkroad(when = "flags & 0x0001 != 0")]
    pub item: Option<u32>,
    /// The client announces a gain only if the amount grows (00DC3B71, 00DC3C73).
    #[silkroad(when = "flags & 0x0002 != 0")]
    pub amount: Option<u16>,
    #[silkroad(when = "flags & 0x0100 != 0")]
    pub bindings: Option<ItemBindings>,
    #[silkroad(when = "flags & 0x0200 != 0")]
    pub remaining_seconds: Option<u32>,
    #[silkroad(when = "flags & 0x8000 != 0")]
    pub scroll_state: Option<u8>,
}

impl BagItemUpdate {
    pub fn item(slot: u8, item: u32) -> Self {
        Self { kind: 0, slot, flags: 1, item: Some(item), amount: None, bindings: None, remaining_seconds: None, scroll_state: None }
    }

    pub fn amount(slot: u8, amount: u16) -> Self {
        Self { kind: 0, slot, flags: 2, item: None, amount: Some(amount), bindings: None, remaining_seconds: None, scroll_state: None }
    }
}

/// The four binding lists of an item (01061B20).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct ItemBindings {
    pub sockets: InventoryItemBindingData,
    pub advanced: InventoryItemBindingData,
    pub timed: InventoryItemBindingData,
    pub fourth: InventoryItemBindingData,
}

/// The same message for the scroll of a pet or transport.
pub type PetScrollUpdate = BagItemUpdate;

impl BagItemUpdate {
    /// Replaces all four lists. For an awakening item the client then tells the
    /// player the new level and the time (00DC4644).
    pub fn bindings(slot: u8, bindings: ItemBindings) -> Self {
        Self { kind: 0, slot, flags: 0x0100, item: None, amount: None, bindings: Some(bindings), remaining_seconds: None, scroll_state: None }
    }

    const REMAINING_TIME: u16 = 0x0200;
    const SCROLL_STATE: u16 = 0x8000;

    pub fn new(slot: u8, state: &PetScrollState) -> Self {
        let (state, record) = match state {
            PetScrollState::Unused => (1, None),
            PetScrollState::Summoned(record) => (2, Some(record)),
            PetScrollState::Dismissed(record) => (3, Some(record)),
            PetScrollState::Dead(record) => (4, Some(record)),
        };
        let remaining_seconds = record.and_then(|record| record.remaining_seconds);
        let time = if remaining_seconds.is_some() { Self::REMAINING_TIME } else { 0 };
        Self { kind: 0, slot, flags: Self::SCROLL_STATE | time, item: None, amount: None, bindings: None, remaining_seconds, scroll_state: Some(state) }
    }
}

impl PetScrollRecord {
    /// `level` and `remaining_seconds` are only sent for the kinds that have them.
    pub fn new(model: u32, name: String, level: u8, remaining_seconds: u32) -> Self {
        let named = is_named_companion_ref(model);
        let timed = is_ability_pet_ref(model);
        Self {
            model,
            name: named.then_some(name),
            level: (named && !timed).then_some(level),
            remaining_seconds: timed.then_some(remaining_seconds),
            timed_jobs: named.then_some(0),
        }
    }
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<CompanionRequest>()
        .register_incoming::<DismissMercenaries>()
        .register_outgoing::<DismissMercenariesReply>()
        .register_incoming::<DismissPet>()
        .register_incoming::<PetReleaseRequest>()
        .register_incoming::<SellTransport>()
        .register_outgoing::<SellTransportReply>()
        .register_incoming::<PetRenameRequest>()
        .register_incoming::<PetSettingsRequest>()
        .register_outgoing::<CompanionResponse>()
        .register_outgoing::<RidingInfo>()
        .register_outgoing::<CompanionUpdate>()
        .register_outgoing::<SpecialtyQuotes>()
        .register_outgoing::<DismissPetResult>()
        .register_outgoing::<PetReleaseResponse>()
        .register_outgoing::<PetRenameResponse>()
        .register_outgoing::<PetSettingsResponse>()
        .register_outgoing::<PetScrollUpdate>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_serde::SerdeContext;
    use crate::inventory::*;
    use crate::mounts::*;
    use crate::spawn::tests::*;

    #[test]
    fn specialty_quotes_are_counted_little_endian_pairs() {
        assert_eq!(SpecialtyQuotes::ID, 0x30e3);
        exact(SpecialtyQuotes { quotes: vec![] }, &[0]);
        let quotes = vec![
            SpecialtyQuote { item_id: 43102, unit_gold: 12400 },
            SpecialtyQuote { item_id: 0x01020304, unit_gold: 0x05060708 },
        ];
        exact(SpecialtyQuotes { quotes }, &[2, 94, 168, 0, 0, 112, 48, 0, 0, 4, 3, 2, 1, 8, 7, 6, 5]);
        let mut short = &[1u8, 94, 168, 0, 0, 112, 48, 0][..];
        assert!(SpecialtyQuotes::read_from(&mut short, &SerdeContext::default()).is_err());
    }

    const PET: u32 = 0x01020304;
    const MODEL: [u8; 4] = TEST_ABILITY_PET.to_le_bytes();

    fn exact<T: Serialize + Deserialize + ByteSize>(value: T, expected: &[u8]) {
        ensure_test_ref_ids();
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        value.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], expected);
        assert_eq!(value.byte_size(), expected.len());
        let mut input = expected;
        let copy = T::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        bytes.clear();
        copy.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], expected);
        assert!(T::read_from(&mut &expected[..expected.len() - 1], &ctx).is_err());
    }

    #[test]
    fn mercenary_dismissal_has_no_target_or_success_payload() {
        assert_eq!(DismissMercenaries::ID, 0x725a);
        assert_eq!(DismissMercenariesReply::ID, 0xb25a);
        assert_eq!(DismissMercenaries.byte_size(), 0);
        assert_eq!(DismissMercenaries::read_from(&mut &[][..], &SerdeContext::default()).unwrap(), DismissMercenaries);
        exact(DismissMercenariesReply::Success, &[1]);
        exact(DismissMercenariesReply::Failure(0x4406), &[2, 6, 0x44]);
    }

    fn potion(count: u16) -> ItemContentData {
        ItemContentData::new_expendable(5, ExpendableItemContentData::new(count))
    }

    #[test]
    fn pet_commands_match_the_1696_senders_and_readers() {
        assert_eq!(
            [DismissPet::ID, PetRenameRequest::ID, PetSettingsRequest::ID],
            [0x7116, 0x7117, 0x7420]
        );
        exact(DismissPet { unique_id: PET }, &[4, 3, 2, 1]);
        exact(DismissPetResult::Success, &[1]);
        assert_eq!((PetReleaseRequest::ID, PetReleaseResponse::ID), (0x70C6, 0xB0C6));
        exact(PetReleaseRequest { pet: PET }, &[4, 3, 2, 1]);
        exact(PetReleaseResponse::Success, &[1]);
        exact(PetReleaseResponse::Failure { reason: 0x1803 }, &[2, 3, 0x18]);
        exact(DismissPetResult::Failure { reason: 0x1803 }, &[2, 3, 0x18]);
        exact(PetRenameRequest { pet: PET, name: "Bo".into() }, &[4, 3, 2, 1, 2, 0, b'B', b'o']);
        exact(PetRenameResponse::Success, &[1]);
        exact(PetRenameResponse::Failure { reason: 0x1803 }, &[2, 3, 0x18]);
        exact(PetSettingsRequest { pet: PET, kind: 2, settings: 0x80 }, &[4, 3, 2, 1, 2, 0x80, 0, 0, 0]);
        exact(
            PetSettingsResponse::Success { pet: PET, kind: 2, settings: 0x80 },
            &[1, 4, 3, 2, 1, 2, 0x80, 0, 0, 0],
        );
        exact(PetSettingsResponse::Failure { reason: 3 }, &[2, 3, 0]);
    }

    /// 00AC7440 writes both commands, 00D998C0 reads the refusal.
    #[test]
    fn commands_for_an_attack_pet() {
        use crate::mounts::{COMPANION_ATTACK, COMPANION_FOLLOW};
        let command = |operation, payload: &[u8]| CompanionRequest { vehicle: 7, operation, payload: payload.to_vec() };
        assert_eq!(command(COMPANION_ATTACK, &[1, 2, 0, 0]).attack(), Some(513));
        assert_eq!(command(COMPANION_ATTACK, &[1, 2, 0]).attack(), None);
        assert_eq!(command(COMPANION_ATTACK, &[1, 2, 0, 0]).pickup(), None);
        assert!(command(COMPANION_FOLLOW, &[]).follow() && !command(COMPANION_FOLLOW, &[1]).follow());
        let refusal =
            CompanionResponse::Failure { operation: COMPANION_ATTACK, reason: 0x3006, vehicle: 7, item: None };
        let mut bytes = bytes::BytesMut::new();
        refusal.write_to(&mut bytes, &Default::default()).unwrap();
        assert_eq!(&bytes[..], [2, 2, 6, 0x30, 7, 0, 0, 0]);
    }

    #[test]
    fn pickup_replies_always_name_the_pet_and_the_drop() {
        let request = CompanionRequest { vehicle: PET, operation: 8, payload: vec![9, 0, 0, 0] };
        assert_eq!(request.pickup(), Some(9));
        assert_eq!(CompanionRequest { operation: 2, ..request.clone() }.pickup(), None);
        assert_eq!(CompanionRequest { payload: vec![9, 0, 0], ..request }.pickup(), None);
        exact(
            CompanionResponse::Success { operation: 8, vehicle: PET, item: Some(9) },
            &[1, 8, 4, 3, 2, 1, 9, 0, 0, 0],
        );
        exact(
            CompanionResponse::Failure { operation: 8, reason: 0x18b4, vehicle: PET, item: Some(9) },
            &[2, 8, 0xb4, 0x18, 4, 3, 2, 1, 9, 0, 0, 0],
        );
    }

    #[test]
    fn owner_window_carries_the_pet_bag_and_scroll_position() {
        assert_eq!(RidingInfo::ID, 0x30c8);
        let mut wire = vec![4, 3, 2, 1];
        wire.extend(MODEL);
        wire.extend([109, 0, 0, 0, 109, 0, 0, 0, 0x80, 0, 0, 0, 2, 0, b'B', b'o', 140, 1]);
        // slot, rent header, item, count
        wire.extend([30, 0, 0, 0, 0, 5, 0, 0, 0, 7, 0]);
        wire.extend([0, 0, 0, 0, 17]);
        exact(
            RidingInfo {
                pet: Some(PetInfo { settings: 0x80, name: "Bo".into() }),
                inventory_slots: 140,
                items: Some(PetBagItems { items: vec![InventoryItemData::new(30, RentInfo::Empty, potion(7))] }),
                source: Some(PetSource { owner: 0, slot: 17 }),
                ..RidingInfo::vehicle(PET, TEST_ABILITY_PET, 109, 109)
            },
            &wire,
        );
        // A ridden horse keeps the short form of docs/riding-horses.md.
        exact(
            RidingInfo::vehicle(PET, 2191, 982, 983),
            &[4, 3, 2, 1, 143, 8, 0, 0, 214, 3, 0, 0, 215, 3, 0, 0, 0],
        );
        assert_eq!(CompanionUpdate::ID, 0x30c9);
        exact(CompanionUpdate { companion: PET, change: CompanionChange::Removed }, &[4, 3, 2, 1, 1]);
        exact(
            CompanionUpdate { companion: PET, change: CompanionChange::Renamed("Bo".into()) },
            &[4, 3, 2, 1, 5, 2, 0, b'B', b'o'],
        );
    }

    #[test]
    fn used_scroll_keeps_the_following_item_aligned() {
        ensure_test_ref_ids();
        let mut scroll = potion(1);
        scroll.res_id = 7489;
        scroll.expendable_data = None;
        let record = PetScrollRecord::new(TEST_ABILITY_PET, "Bo".into(), 1, 0x0102);
        scroll.pet_state = Some(PetScrollState::Dismissed(record.clone()));
        let mut wire = vec![0x41, 0x1d, 0, 0, 3];
        wire.extend(MODEL);
        wire.extend([2, 0, b'B', b'o', 2, 1, 0, 0, 0]);
        exact(scroll, &wire);
        assert_eq!(PetScrollUpdate::ID, 0x3040);
        exact(
            PetScrollUpdate::new(17, &PetScrollState::Summoned(record)),
            &[0, 17, 0x00, 0x82, 2, 1, 0, 0, 2],
        );
    }

    #[test]
    fn a_smaller_stack_names_only_its_slot_and_amount() {
        assert_eq!(BagItemUpdate::ID, 0x3040);
        exact(BagItemUpdate::amount(18, 0x0102), &[0, 18, 2, 0, 2, 1]);
        exact(BagItemUpdate::item(18, 0x0102_0304), &[0, 18, 1, 0, 4, 3, 2, 1]);
    }

    /// The registry has one encoder for each opcode. A second type with the same
    /// one compiles and is never sent.
    #[test]
    fn the_registry_sends_every_kind_of_3040() {
        let registry = super::register_agent_packets(skrillax_stream::registry::PacketRegistry::builder()).build().unwrap();
        let context = SerdeContext::default();
        assert!(registry.encode(PetScrollUpdate::new(17, &PetScrollState::Unused).into(), &context).is_ok());
        assert!(registry.encode(BagItemUpdate::amount(18, 3).into(), &context).is_ok());
    }

    /// The registry has one encoder for each opcode. A second type with the same
    /// one stops the agent at its start.
    #[test]
    fn boosted_spirit_update_has_the_native_bytes_and_an_encoder() {
        let update = BagItemUpdate::bindings(17, ItemBindings {
            sockets: InventoryItemBindingData::sockets(&[-((5 << 32) | 1_700_000_000), -1, -1]),
            advanced: InventoryItemBindingData::advanced(0),
            timed: InventoryItemBindingData::timed(5, 10_800),
            fourth: InventoryItemBindingData::new(4, 0),
        });
        exact(update.clone(), &[0, 17, 0, 1, 1, 0, 2, 0, 3, 1, 0, 0, 0, 5, 0, 0x30, 0x2a, 0, 0, 4, 0]);
        let registry = super::register_agent_packets(skrillax_stream::registry::PacketRegistry::builder()).build().unwrap();
        assert!(registry.encode(update.into(), &SerdeContext::default()).is_ok());
    }

    /// 01062B3D to 01062D98: the record depends on the kind of the companion.
    #[test]
    fn scrolls_of_transports_and_attack_pets_have_their_own_record() {
        ensure_test_ref_ids();
        let mut cart = potion(1);
        cart.res_id = 43087;
        cart.expendable_data = None;
        cart.pet_state = Some(PetScrollState::Unused);
        exact(cart.clone(), &[0x4f, 0xa8, 0, 0, 1]);
        cart.pet_state = Some(PetScrollState::Summoned(PetScrollRecord::new(TEST_TRANSPORT, "x".into(), 1, 9)));
        exact(cart, &[0x4f, 0xa8, 0, 0, 2, 0x92, 0x5f, 1, 0]);
        let state = PetScrollState::Dismissed(PetScrollRecord::new(TEST_TRANSPORT, String::new(), 1, 9));
        exact(PetScrollUpdate::new(17, &state), &[0, 17, 0x00, 0x80, 3]);
        let mut flute = potion(1);
        flute.res_id = 7488;
        flute.expendable_data = None;
        flute.pet_state = Some(PetScrollState::Dead(PetScrollRecord::new(TEST_ATTACK_PET, "Bo".into(), 7, 9)));
        exact(flute, &[0x40, 0x1d, 0, 0, 4, 0x93, 0x5f, 1, 0, 2, 0, b'B', b'o', 7, 0]);
    }

    /// 00885220 writes the three forms of 704C. 00DD4E00 reads 3057, 00DDA3E0
    /// reads 30BF and 00DC34C0 reads 3040.
    #[test]
    fn care_and_death_of_a_pet() {
        use crate::world::*;
        assert_eq!((ItemUseRequest::ID, EntityBarsUpdate::ID, EntityUpdateState::ID), (0x704C, 0x3057, 0x30BF));
        // Kits and cures name the pet, the revival item names the scroll.
        for (wire, slot, extra) in [
            (&[20, 0x30, 0x0C, 1, 4, 4, 3, 2, 1][..], 20, vec![4, 3, 2, 1]),
            (&[21, 0x30, 0x0C, 1, 6, 17][..], 21, vec![17]),
        ] {
            let request = ItemUseRequest::read_from(&mut &wire[..], &SerdeContext::default()).unwrap();
            // Flags of the item sit in the low four bits of the word.
            let types = [4, 6].map(|kind| silkroad_definitions::TypeId(3, 3, 1, kind));
            let mut flagged = request.clone();
            flagged.type_id[0] |= 0x0f;
            assert_eq!(types.map(|kind| request.is_for(kind)), [slot == 20, slot == 21]);
            assert_eq!(types.map(|kind| flagged.is_for(kind)), [slot == 20, slot == 21]);
            assert_eq!(request, ItemUseRequest { slot, type_id: wire[1..5].try_into().unwrap(), extra });
            assert_eq!(flagged.kind(), wire[1..5], "the low four bits are flags");
        }
        exact(EntityBarsUpdate::hp(PET, EntityBarUpdateSource::Potion, 80), &[4, 3, 2, 1, 0x20, 0, 1, 80, 0, 0, 0]);
        // 009E0C60 reads no level for burn, poison (3, 4), petrify (12) and hidden (23).
        for (effects, levels, wire) in [
            (0x18_u32, &[5, 6][..], &[][..]),
            (0x0080_1858, &[1, 2, 3, 4, 5, 6][..], &[3, 4][..]),
            (0x01FF_FFFF, &std::array::from_fn::<u8, 25, _>(|bit| bit as u8)[..], &[
                6, 7, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 24,
            ][..]),
        ] {
            let updates = EntityBarUpdates::status(effects, levels);
            let bytes = [&[4, 3, 2, 1, 1, 0, 4][..], &effects.to_le_bytes(), wire].concat();
            exact(EntityBarsUpdate { unique_id: PET, source: EntityBarUpdateSource::Damage, updates }, &bytes);
        }
        exact(EntityUpdateState::life(PET, AliveState::Dead), &[4, 3, 2, 1, 0, 2]);
        ensure_test_ref_ids();
        let dead = PetScrollState::Dead(PetScrollRecord::new(TEST_ATTACK_PET, "Bo".into(), 7, 9));
        exact(PetScrollUpdate::new(17, &dead), &[0, 17, 0x00, 0x80, 4]);
    }

    #[test]
    fn trade_goods_name_their_owner() {
        ensure_test_ref_ids();
        let mut goods = ItemContentData::new_expendable(TEST_TRADE_GOODS, ExpendableItemContentData::new(40));
        exact(goods.clone(), &[0xa5, 0x5f, 1, 0, 40, 0, 0, 0]);
        goods.trade_owner = Some("Me".into());
        exact(goods, &[0xa5, 0x5f, 1, 0, 40, 0, 2, 0, b'M', b'e']);
    }

    #[test]
    fn cargo_trades_match_00876fe0_and_00877e00() {
        use InventoryOperationRequest as Q;
        use InventoryOperationResponseData as R;
        exact(
            Q::BuyCargo { pet: PET, tab: 1, slot: 2, amount: 40, npc_unique_id: 9 },
            &[0x13, 4, 3, 2, 1, 1, 2, 40, 0, 9, 0, 0, 0],
        );
        exact(
            R::BuyCargo { pet: PET, tab: 1, slot: 2, amount: 40, destinations: vec![5], rent_info: vec![RentInfo::Empty] },
            &[0x13, 4, 3, 2, 1, 1, 2, 40, 0, 1, 5, 0, 0, 0, 0],
        );
        exact(
            Q::SellCargo { pet: PET, slot: 5, amount: 40, npc_unique_id: 9 },
            &[0x14, 4, 3, 2, 1, 5, 40, 0, 9, 0, 0, 0],
        );
        exact(
            R::SellCargo { pet: PET, slot: 5, amount: 40, npc_unique_id: 9, buyback_slot: 0 },
            &[0x14, 4, 3, 2, 1, 5, 40, 0, 9, 0, 0, 0, 0],
        );
    }

    #[test]
    fn transports_and_attack_pets_open_their_own_window() {
        ensure_test_ref_ids();
        let mut info = RidingInfo::vehicle(PET, TEST_TRANSPORT, 5, 6);
        info.inventory_slots = 32;
        info.items = Some(PetBagItems { items: vec![] });
        info.cargo_owner = Some(0);
        exact(info, &[4, 3, 2, 1, 0x92, 0x5f, 1, 0, 5, 0, 0, 0, 6, 0, 0, 0, 32, 0, 0, 0, 0, 0]);
        let mut info = RidingInfo::vehicle(PET, TEST_ATTACK_PET, 5, 6);
        info.growth = Some(PetGrowth { experience: 8, level: 7, satiety: 10000 });
        info.pet = Some(PetInfo { settings: 1, name: "Bo".into() });
        info.source = Some(PetSource { owner: 0, slot: 17 });
        exact(info, &[
            4, 3, 2, 1, 0x93, 0x5f, 1, 0, 5, 0, 0, 0, 6, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 7, 0x10, 0x27, 0, 0, 1, 0, 0,
            0, 2, 0, b'B', b'o', 0, 0, 0, 0, 0, 17,
        ]);
        let update = |change| CompanionUpdate { companion: PET, change };
        exact(
            update(CompanionChange::Experience { amount: -2, source: 9 }),
            &[4, 3, 2, 1, 3, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 9, 0, 0, 0],
        );
        exact(update(CompanionChange::Hunger(9)), &[4, 3, 2, 1, 4, 9, 0, 0, 0]);
        exact(update(CompanionChange::Model(9)), &[4, 3, 2, 1, 7, 9, 0, 0, 0]);
    }

    #[test]
    fn pet_bag_operations_match_00876440() {
        use InventoryOperationRequest as Q;
        use InventoryOperationResponseData as R;
        exact(Q::MovePetItem { pet: PET, source: 3, target: 30, amount: 7 }, &[0x10, 4, 3, 2, 1, 3, 30, 7, 0]);
        exact(R::MovePetItem { pet: PET, source: 3, target: 30, amount: 7 }, &[0x10, 4, 3, 2, 1, 3, 30, 7, 0]);
        exact(Q::DropPetItem { pet: PET, slot: 3 }, &[0x12, 4, 3, 2, 1, 3]);
        exact(R::DropPetItem { pet: PET, slot: 3 }, &[0x12, 4, 3, 2, 1, 3]);
        exact(Q::WithdrawPetItem { pet: PET, pet_slot: 3, inventory_slot: 17 }, &[0x1a, 4, 3, 2, 1, 3, 17]);
        exact(R::WithdrawPetItem { pet: PET, pet_slot: 3, inventory_slot: 17 }, &[0x1a, 4, 3, 2, 1, 3, 17]);
        exact(Q::DepositPetItem { pet: PET, inventory_slot: 17, pet_slot: 3 }, &[0x1b, 4, 3, 2, 1, 17, 3]);
        exact(R::DepositPetItem { pet: PET, inventory_slot: 17, pet_slot: 3 }, &[0x1b, 4, 3, 2, 1, 17, 3]);
        exact(
            R::PetPickup { pet: PET, slot: 3, item: ItemInfo { rent: RentInfo::Empty, content: potion(7) } },
            &[0x11, 4, 3, 2, 1, 3, 0, 0, 0, 0, 5, 0, 0, 0, 7, 0],
        );
        exact(
            R::PetPickupForOwner { pet: PET, received: ItemPickupData::gold(9) },
            &[0x1c, 4, 3, 2, 1, 0xfe, 9, 0, 0, 0],
        );
    }

    #[test]
    fn spawned_pet_names_its_owner() {
        use crate::movement::{EntityMovementState, MovementType, Position};
        use crate::spawn::{EntitySpawn, EntityTypeSpawnData};
        use crate::world::*;
        let mut wire = MODEL.to_vec();
        wire.extend([4, 3, 2, 1]);
        ensure_test_ref_ids();
        let position = Position::new(25000, 1.0, 2.0, 3.0, 4);
        let movement = EntityMovementState::standing(MovementType::Running, 0, 4);
        let entity_state = EntityState {
            alive: AliveState::Alive,
            unknown1: 0,
            action_state: ActionState::None,
            body_state: BodyState::None,
            unknown2: 0,
            walk_speed: 50.0,
            run_speed: 120.0,
            berserk_speed: 120.0,
            active_buffs: vec![],
        };
        let ctx = SerdeContext::default();
        let _catalog = crate::wire_entity::WireEntityCatalog::install(&ctx);
        let mut middle = bytes::BytesMut::new();
        position.write_to(&mut middle, &ctx).unwrap();
        movement.write_to(&mut middle, &ctx).unwrap();
        entity_state.write_to(&mut middle, &ctx).unwrap();
        wire.extend_from_slice(&middle);
        // options, pet name, owner name, job, owner, summon effect
        wire.extend([0, 2, 0, b'B', b'o', 2, 0, b'M', b'e', 0, 8, 0, 0, 0, 1]);
        let spawn = EntitySpawn::new(EntityTypeSpawnData::Companion {
            ref_id: TEST_ABILITY_PET,
            unique_id: PET,
            position,
            movement,
            entity_state: entity_state.clone(),
            interaction_options: InteractOptions::None,
            name: "Bo".into(),
            owner_name: "Me".into(),
            job_type: 0,
            attack_state: None,
            owner: 8,
            spawn_event: 1,
        });
        let mut bytes = bytes::BytesMut::new();
        spawn.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &wire[..]);

        // A transport has no name, but one more byte before its owner.
        let mut wire = TEST_TRANSPORT.to_le_bytes().to_vec();
        wire.extend([4, 3, 2, 1]);
        wire.extend_from_slice(&middle);
        wire.extend([0, 2, 0, b'M', b'e', 1, 0, 8, 0, 0, 0, 0]);
        let spawn = EntitySpawn::new(EntityTypeSpawnData::Transport {
            ref_id: TEST_TRANSPORT,
            unique_id: PET,
            position,
            movement,
            entity_state: entity_state.clone(),
            interaction_options: InteractOptions::None,
            owner_name: "Me".into(),
            owner_job: 1,
            state: 0,
            owner: 8,
            spawn_event: 0,
        });
        bytes.clear();
        spawn.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &wire[..]);

        let mut wire = TEST_ATTACK_PET.to_le_bytes().to_vec();
        wire.extend([4, 3, 2, 1]);
        wire.extend_from_slice(&middle);
        wire.extend([0, 2, 0, b'B', b'o', 2, 0, b'M', b'e', 1, 0, 8, 0, 0, 0, 0]);
        let spawn = EntitySpawn::new(EntityTypeSpawnData::Companion {
            ref_id: TEST_ATTACK_PET,
            unique_id: PET,
            position,
            movement,
            entity_state,
            interaction_options: InteractOptions::None,
            name: "Bo".into(),
            owner_name: "Me".into(),
            job_type: 1,
            attack_state: Some(0),
            owner: 8,
            spawn_event: 0,
        });
        bytes.clear();
        spawn.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &wire[..]);
    }
}
