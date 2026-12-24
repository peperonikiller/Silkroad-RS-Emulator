//! Native 1.696 pet messages. Every layout was read from the client code named
//! next to it. See docs/systems/companions.md for what is still missing.
use crate::inventory::{InventoryItemData, PetScrollRecord, PetScrollState};
use crate::mounts::{CompanionRequest, CompanionResponse};
use crate::spawn::is_ability_pet_ref;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// Largest pet bag that the server creates: five pages of 28.
pub const PET_BAG_PAGE: u8 = 28;

/// Sent to the owner before the 3015 spawn (00DD4840, 00AD2FE0, 00754ED0).
/// The client stops if it still has a window for the same world ID.
#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x30C8)]
pub struct CompanionInfo {
    pub companion: u32,
    pub reference: u32,
    pub hp: u32,
    pub max_hp: u32,
    #[silkroad(when = "is_ability_pet_ref(reference)")]
    pub settings: Option<u32>,
    #[silkroad(when = "is_ability_pet_ref(reference)")]
    pub name: Option<String>,
    pub inventory_size: u8,
    #[silkroad(when = "inventory_size != 0")]
    pub items: Option<PetBagItems>,
    /// Read and dropped by the client. Absent for ridden vehicles.
    #[silkroad(when = "is_ability_pet_ref(reference)")]
    pub unused: Option<u32>,
    /// Absolute bag position of the scroll that the pet came from.
    #[silkroad(when = "is_ability_pet_ref(reference)")]
    pub scroll_slot: Option<u8>,
}

/// A count byte and that many items.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetBagItems {
    pub items: Vec<InventoryItemData>,
}

impl CompanionInfo {
    pub fn vehicle(companion: u32, reference: u32, hp: u32, max_hp: u32) -> Self {
        Self {
            companion,
            reference,
            hp,
            max_hp,
            settings: None,
            name: None,
            inventory_size: 0,
            items: None,
            unused: None,
            scroll_slot: None,
        }
    }
}

/// 00DD3CD0. The other operations are experience, hunger and vehicle changes
/// whose readers are virtual and have not been followed.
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
    #[silkroad(value = 5)]
    Renamed(String),
}

/// Put a pet away (sender 00D3CD70).
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7116)]
pub struct PetDismissRequest {
    pub pet: u32,
}

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB116)]
pub enum PetDismissResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// Sender 00E587D0. The new name arrives through 30C9 operation 5.
#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7117)]
pub struct PetRenameRequest {
    pub pet: u32,
    pub name: String,
}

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
/// fields that follow. Only the pair for a pet scroll is modelled.
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x3040)]
pub struct PetScrollUpdate {
    kind: u8,
    pub slot: u8,
    flags: u16,
    pub remaining_seconds: u32,
    pub state: u8,
}

impl PetScrollUpdate {
    const REMAINING_TIME: u16 = 0x0200;
    const SCROLL_STATE: u16 = 0x8000;

    pub fn new(slot: u8, state: &PetScrollState) -> Self {
        let (state, remaining_seconds) = match state {
            PetScrollState::Unused => (1, 0),
            PetScrollState::Summoned(record) => (2, record.remaining_seconds),
            PetScrollState::Dismissed(record) => (3, record.remaining_seconds),
        };
        Self {
            kind: 0,
            slot,
            flags: Self::REMAINING_TIME | Self::SCROLL_STATE,
            remaining_seconds,
            state,
        }
    }
}

impl PetScrollRecord {
    pub fn new(model: u32, name: String, remaining_seconds: u32) -> Self {
        Self { model, name, remaining_seconds, timed_jobs: 0 }
    }
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<CompanionRequest>()
        .register_incoming::<PetDismissRequest>()
        .register_incoming::<PetRenameRequest>()
        .register_incoming::<PetSettingsRequest>()
        .register_outgoing::<CompanionResponse>()
        .register_outgoing::<CompanionInfo>()
        .register_outgoing::<CompanionUpdate>()
        .register_outgoing::<PetDismissResponse>()
        .register_outgoing::<PetRenameResponse>()
        .register_outgoing::<PetSettingsResponse>()
        .register_outgoing::<PetScrollUpdate>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrillax_serde::SerdeContext;
    use crate::inventory::*;
    use crate::spawn::tests::{ensure_test_ref_ids, TEST_ABILITY_PET};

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

    fn potion(count: u16) -> ItemContentData {
        ItemContentData::new_expendable(5, ExpendableItemContentData::new(count))
    }

    #[test]
    fn pet_commands_match_the_1696_senders_and_readers() {
        assert_eq!(
            [PetDismissRequest::ID, PetRenameRequest::ID, PetSettingsRequest::ID],
            [0x7116, 0x7117, 0x7420]
        );
        exact(PetDismissRequest { pet: PET }, &[4, 3, 2, 1]);
        exact(PetDismissResponse::Success, &[1]);
        exact(PetDismissResponse::Failure { reason: 0x1803 }, &[2, 3, 0x18]);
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
        assert_eq!(CompanionInfo::ID, 0x30c8);
        let mut wire = vec![4, 3, 2, 1];
        wire.extend(MODEL);
        wire.extend([109, 0, 0, 0, 109, 0, 0, 0, 0x80, 0, 0, 0, 2, 0, b'B', b'o', 140, 1]);
        // slot, rent header, item, count
        wire.extend([30, 0, 0, 0, 0, 5, 0, 0, 0, 7, 0]);
        wire.extend([0, 0, 0, 0, 17]);
        exact(
            CompanionInfo {
                companion: PET,
                reference: TEST_ABILITY_PET,
                hp: 109,
                max_hp: 109,
                settings: Some(0x80),
                name: Some("Bo".into()),
                inventory_size: 140,
                items: Some(PetBagItems { items: vec![InventoryItemData::new(30, RentInfo::Empty, potion(7))] }),
                unused: Some(0),
                scroll_slot: Some(17),
            },
            &wire,
        );
        // A ridden horse keeps the short form of docs/riding-horses.md.
        exact(
            CompanionInfo::vehicle(PET, 2191, 982, 983),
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
        let record = PetScrollRecord::new(TEST_ABILITY_PET, "Bo".into(), 0x0102);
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
        let spawn = EntitySpawn::new(EntityTypeSpawnData::AbilityPet {
            ref_id: TEST_ABILITY_PET,
            unique_id: PET,
            position,
            movement,
            entity_state,
            interaction_options: InteractOptions::None,
            name: "Bo".into(),
            owner_name: "Me".into(),
            owner_job: 0,
            owner: 8,
            spawn_event: 1,
        });
        let mut bytes = bytes::BytesMut::new();
        spawn.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &wire[..]);
    }
}
