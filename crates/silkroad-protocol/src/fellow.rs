//! Native 1.696 messages that only fellow pets (type 1.2.3.9) use. Their window
//! and scroll share `mounts` and `companions`. See docs/systems/fellow-pets.md.
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// 00DDC490 and 007430B0. The client stops if the pet is of another kind. The
/// names are those of the labels in pet_ui.2dt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x3422)]
pub struct FellowStats {
    pub pet: u32,
    pub strength: u16,
    pub intelligence: u16,
    /// Lowest and highest.
    pub physical_attack: [u32; 2],
    pub magical_attack: [u32; 2],
    pub physical_defense: u16,
    pub magical_defense: u16,
    pub physical_resistance: u16,
    pub magical_resistance: u16,
    pub hit_rate: u16,
    pub evasion_rate: u16,
    pub block_rate: u16,
    pub critical: u16,
    pub max_health: u32,
}

/// "[%d]skill point(s) gained." (00DD6AE0). The stored skill points in the window of a fellow pet
/// become 0. The message only shows this, the points of the master have a message of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x3426)]
pub struct FellowPointsReturned {
    pub pet: u32,
    pub points: u32,
}

/// Switch the automatic use of a skill (sender 00E56D40).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7421)]
pub struct FellowSkillSwitch {
    pub pet: u32,
    pub skill: u32,
    pub on: bool,
}

/// 00DD69B0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB421)]
pub enum FellowSkillSwitched {
    #[silkroad(value = 1)]
    Success { pet: u32, skill: u32, on: bool },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// Take a skill book out with an item (sender 00E5D5B0). No item of 1.696 does
/// this, so the server refuses every request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7425)]
pub struct FellowSkillRemoval {
    pub pet: u32,
    /// Unknown. Perhaps the NPC or the skill.
    pub unknown: u32,
    pub item_slot: u8,
    pub place: u8,
}

/// 00DD6930.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB425)]
pub enum FellowSkillRemoved {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// Evolution (00E5BC10) and the transfer of a level (00E5EFA0). Every slot is an
/// absolute position in the bag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7427)]
pub struct FellowGrowthRequest {
    /// The window remembers this number from its opening, probably an NPC.
    pub origin: u32,
    pub action: FellowGrowthAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum FellowGrowthAction {
    /// `choice` is 0 for aggressive, 1 for defensive and 2 for support (00E5BADE).
    #[silkroad(value = 1)]
    Evolve { item_slot: u8, scroll_slot: u8, choice: u8 },
    #[silkroad(value = 2)]
    TransferLevel { item_slot: u8, source_slot: u8, target_slot: u8 },
}

/// 00DD62C0. The client takes one of the item away by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB427)]
pub enum FellowGrowthResponse {
    #[silkroad(value = 1)]
    Evolution { result: EvolutionResult },
    #[silkroad(value = 2)]
    Transfer { result: TransferResult },
}

/// Step 1 (in progress) is not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum EvolutionResult {
    #[silkroad(value = 2)]
    Done { unused: u32, gold: u64, item_slot: u8, scroll_slot: u8, scroll: u32, model: u32 },
    #[silkroad(value = 3)]
    Failed { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum TransferResult {
    /// The source falls back to level 1 and the target gets `level`.
    #[silkroad(value = 2)]
    Done { unused: u32, gold: u64, level: u8, item_slot: u8, source_slot: u8, target_slot: u8 },
    #[silkroad(value = 3)]
    Failed { reason: u16 },
}

/// Repair one worn piece at a smith (sender 00884D20).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7547)]
pub struct FellowRepairRequest {
    pub npc: u32,
    pub pet: u32,
    pub slot: u32,
}

/// 00DDA240. Success carries nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB547)]
pub enum FellowRepairResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<FellowSkillSwitch>()
        .register_incoming::<FellowSkillRemoval>()
        .register_incoming::<FellowGrowthRequest>()
        .register_incoming::<FellowRepairRequest>()
        .register_outgoing::<FellowStats>()
        .register_outgoing::<FellowPointsReturned>()
        .register_outgoing::<FellowSkillSwitched>()
        .register_outgoing::<FellowSkillRemoved>()
        .register_outgoing::<FellowGrowthResponse>()
        .register_outgoing::<FellowRepairResponse>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companions::{CompanionChange, CompanionUpdate, PetScrollUpdate};
    use crate::inventory::{InventoryOperationRequest, InventoryOperationResponseData, PetScrollRecord, PetScrollState};
    use crate::mounts::{CompanionRequest, FellowGrowth, FellowSource, PetGrowth, PetInfo, RidingInfo, COMPANION_SKILL};
    use crate::spawn::tests::{ensure_test_ref_ids, TEST_FELLOW};
    use skrillax_serde::SerdeContext;

    const PET: u32 = 0x01020304;

    fn exact<T: Serialize + Deserialize + ByteSize>(value: T, expected: &[u8]) {
        ensure_test_ref_ids();
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        value.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], expected);
        assert_eq!(value.byte_size(), expected.len());
        let mut input = expected;
        T::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        assert!(T::read_from(&mut &expected[..expected.len() - 1], &ctx).is_err());
    }

    #[test]
    fn the_window_of_a_fellow_follows_its_own_reader() {
        let mut wire = vec![4, 3, 2, 1];
        wire.extend(TEST_FELLOW.to_le_bytes());
        // Health and its maximum, experience, level, satiety.
        wire.extend([200, 0, 0, 0, 0, 1, 0, 0, 82, 0, 0, 0, 0, 0, 0, 0, 7, 0xa0, 0x8c, 0, 0]);
        // Remainder, stored points, switches, settings, name.
        wire.extend([1, 2, 5, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 2, 0, b'B', b'o']);
        // No slots, then the tail with the extra byte.
        wire.extend([0, 9, 0, 0, 0, 0, 21]);
        exact(
            RidingInfo {
                growth: Some(PetGrowth { experience: 82, level: 7, satiety: 36_000 }),
                fellow: Some(FellowGrowth { sp_remainder: 0x201, stored_sp: 5, auto_skills: 3 }),
                pet: Some(PetInfo { settings: 0, name: "Bo".into() }),
                fellow_source: Some(FellowSource { owner: 9, unused: 0, slot: 21 }),
                ..RidingInfo::vehicle(PET, TEST_FELLOW, 200, 256)
            },
            &wire,
        );
        let record = PetScrollRecord::new(TEST_FELLOW, "Bo".into(), 7, 0);
        assert_eq!((record.level, record.remaining_seconds), (Some(7), None));
        exact(PetScrollUpdate::new(21, &PetScrollState::Summoned(record)), &[0, 21, 0, 0x80, 2]);
    }

    #[test]
    fn values_and_growth() {
        assert_eq!(FellowStats::ID, 0x3422);
        let stats = FellowStats {
            pet: PET, strength: 1, intelligence: 2, physical_attack: [3, 4], magical_attack: [5, 6],
            physical_defense: 7, magical_defense: 8, physical_resistance: 9, magical_resistance: 10,
            hit_rate: 11, evasion_rate: 12, block_rate: 13, critical: 14, max_health: 15,
        };
        let mut wire = vec![4, 3, 2, 1, 1, 0, 2, 0];
        wire.extend((3u32..=6).flat_map(u32::to_le_bytes));
        wire.extend((7u16..=14).flat_map(u16::to_le_bytes));
        wire.extend([15, 0, 0, 0]);
        exact(stats, &wire);
        let growth = CompanionChange::Growth { amount: 1, skill_amount: 2, stored_sp: 3, source: 4 };
        let mut wire = vec![4, 3, 2, 1, 8, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0];
        wire.extend([3, 0, 0, 0, 4, 0, 0, 0]);
        exact(CompanionUpdate { companion: PET, change: growth }, &wire);
        exact(CompanionUpdate { companion: PET, change: CompanionChange::MaxHealth(5) }, &[4, 3, 2, 1, 9, 5, 0, 0, 0]);
    }

    #[test]
    fn requests_and_answers() {
        assert_eq!(
            [FellowSkillSwitch::ID, FellowSkillRemoval::ID, FellowGrowthRequest::ID, FellowRepairRequest::ID],
            [0x7421, 0x7425, 0x7427, 0x7547]
        );
        exact(FellowSkillSwitch { pet: PET, skill: 5, on: true }, &[4, 3, 2, 1, 5, 0, 0, 0, 1]);
        exact(FellowSkillSwitched::Success { pet: PET, skill: 5, on: false }, &[1, 4, 3, 2, 1, 5, 0, 0, 0, 0]);
        exact(FellowSkillSwitched::Failure { reason: 0x4418 }, &[2, 0x18, 0x44]);
        exact(
            FellowSkillRemoval { pet: PET, unknown: 1, item_slot: 17, place: 8 },
            &[4, 3, 2, 1, 1, 0, 0, 0, 17, 8],
        );
        exact(FellowSkillRemoved::Failure { reason: 0x4418 }, &[2, 0x18, 0x44]);
        let evolve = FellowGrowthAction::Evolve { item_slot: 17, scroll_slot: 18, choice: 2 };
        exact(FellowGrowthRequest { origin: 0, action: evolve }, &[0, 0, 0, 0, 1, 17, 18, 2]);
        let transfer = FellowGrowthAction::TransferLevel { item_slot: 17, source_slot: 18, target_slot: 19 };
        exact(FellowGrowthRequest { origin: 0, action: transfer }, &[0, 0, 0, 0, 2, 17, 18, 19]);
        let done = EvolutionResult::Done { unused: 0, gold: 1, item_slot: 17, scroll_slot: 18, scroll: 2, model: 3 };
        exact(
            FellowGrowthResponse::Evolution { result: done },
            &[1, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 17, 18, 2, 0, 0, 0, 3, 0, 0, 0],
        );
        let done =
            TransferResult::Done { unused: 0, gold: 1, level: 30, item_slot: 17, source_slot: 18, target_slot: 19 };
        exact(
            FellowGrowthResponse::Transfer { result: done },
            &[2, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 30, 17, 18, 19],
        );
        let failed = TransferResult::Failed { reason: 0x442a };
        exact(FellowGrowthResponse::Transfer { result: failed }, &[2, 3, 0x2a, 0x44]);
        exact(FellowRepairRequest { npc: 1, pet: 2, slot: 3 }, &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);
        exact(FellowRepairResponse::Success, &[1]);
    }

    #[test]
    fn equipment_moves_and_skill_orders() {
        exact(
            InventoryOperationRequest::EquipFellow { pet: PET, inventory_slot: 20, pet_slot: 2 },
            &[0x31, 4, 3, 2, 1, 20, 2],
        );
        exact(
            InventoryOperationResponseData::UnequipFellow { pet: PET, pet_slot: 2, inventory_slot: 20 },
            &[0x32, 4, 3, 2, 1, 2, 20],
        );
        let order = |operation, payload: &[u8]| CompanionRequest { vehicle: 7, operation, payload: payload.to_vec() };
        assert_eq!(order(COMPANION_SKILL, &[1, 1, 0, 0, 9, 0, 0, 0]).skill(), Some((257, 9)));
        assert_eq!(order(COMPANION_SKILL, &[1, 1, 0, 0]).skill(), None);
        assert_eq!(order(2, &[1, 1, 0, 0, 9, 0, 0, 0]).skill(), None);
    }
}
