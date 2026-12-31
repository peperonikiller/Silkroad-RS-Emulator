//! Native 1.696 riding vehicles and companion scrolls. The owner packet
//! varies by COS subtype. `companions` holds the messages that only pets use.
use crate::inventory::InventoryItemData;
use crate::movement::MovementTarget;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x70CB)]
pub struct RideRequest {
    pub mounted: bool,
    pub vehicle: u32,
}

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB0CB)]
pub enum RideResponse {
    #[silkroad(value = 1)]
    Success { rider: u32, mounted: bool, vehicle: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// Sent to the owner before the 3015 spawn (00DD4840, 00AD2FE0, 00754ED0).
/// The client stops if it still has a window for the same world ID.
#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x30C8)]
pub struct RidingInfo {
    pub vehicle: u32,
    pub reference: u32,
    pub hp: u32,
    pub max_hp: u32,
    #[silkroad(when = "crate::spawn::is_fighting_pet_ref(reference)")]
    pub growth: Option<PetGrowth>,
    #[silkroad(when = "crate::spawn::is_fellow_ref(reference)")]
    pub fellow: Option<FellowGrowth>,
    #[silkroad(when = "crate::spawn::is_named_companion_ref(reference)")]
    pub pet: Option<PetInfo>,
    pub inventory_slots: u8,
    #[silkroad(when = "inventory_slots != 0")]
    pub items: Option<PetBagItems>,
    /// The scroll slot follows for every kind with a name (00754CF0).
    #[silkroad(when = "crate::spawn::is_attack_pet_ref(reference) || crate::spawn::is_ability_pet_ref(reference)")]
    pub source: Option<PetSource>,
    #[silkroad(when = "crate::spawn::is_fellow_ref(reference)")]
    pub fellow_source: Option<FellowSource>,
    /// A transport has the u32 at 00755209 without a slot. Ridden vehicles have neither.
    #[silkroad(when = "crate::spawn::is_transport_ref(reference)")]
    pub cargo_owner: Option<u32>,
}

impl RidingInfo {
    pub fn vehicle(vehicle: u32, reference: u32, hp: u32, max_hp: u32) -> Self {
        Self {
            vehicle,
            reference,
            hp,
            max_hp,
            growth: None,
            fellow: None,
            pet: None,
            inventory_slots: 0,
            items: None,
            source: None,
            fellow_source: None,
            cargo_owner: None,
        }
    }
}

/// A count byte and that many items.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetBagItems {
    pub items: Vec<InventoryItemData>,
}

/// Attack pets (00754F9C) and fellow pets (00742620) have these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct PetGrowth {
    /// Since the last level.
    pub experience: u64,
    pub level: u8,
    /// 10000 is full. Other companions always count as full.
    pub satiety: u32,
}

/// The second half of the growth of a fellow pet (00742620).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct FellowGrowth {
    /// Skill experience that is not a whole point yet.
    pub sp_remainder: u16,
    pub stored_sp: u32,
    /// One bit for each skill that it uses by itself. Its own six come first,
    /// then the books in slots 8 to 13.
    pub auto_skills: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize)]
pub struct FellowSource {
    /// Read and dropped by the client, like the byte after it.
    pub owner: u32,
    pub unused: u8,
    /// Absolute bag position of the scroll. The client stops below 17.
    pub slot: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetInfo {
    pub settings: u32,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetSource {
    /// Read and dropped by the client.
    pub owner: u32,
    /// Absolute bag position of the scroll. The client stops below 17.
    pub slot: u8,
}

/// Put any pet but a horse or transport away (sender 00D3CD70).
#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7116)]
pub struct DismissPet {
    pub unique_id: u32,
}

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB116)]
pub enum DismissPetResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x30C9)]
pub struct RidingRemoved {
    pub vehicle: u32,
    pub operation: u8,
}

/// 70C5 operations for attack and fellow pets (00AC7440).
pub const COMPANION_ATTACK: u8 = 2;
/// The mounted forms of 7023 and 7024 (00D89883 and 00D89AC9).
pub const MOUNT_STOP: u8 = 3;
pub const MOUNT_TURN: u8 = 4;
pub const COMPANION_FOLLOW: u8 = 9;
/// Use a skill of a fellow pet on a target (00741120).
pub const COMPANION_SKILL: u8 = 0x0D;
/// 70C5 and B0C5 operation for collecting a drop.
pub const COMPANION_PICKUP: u8 = 8;
/// Pet charm button, 0087B89A. No payload after the operation.
pub const COMPANION_CHARM: u8 = 0x0B;

// Multiple unrelated companion actions share this envelope. Only decode
// movement inside an exact-length command. A dungeon has longer coordinates.
#[derive(Clone, Debug, Packet)]
#[packet(opcode = 0x70C5)]
pub struct CompanionRequest {
    pub vehicle: u32,
    pub operation: u8,
    pub payload: Vec<u8>,
}

impl CompanionRequest {
    pub fn mounted_heading(&self) -> Option<u16> {
        match (self.operation, self.payload.as_slice()) {
            (MOUNT_STOP | MOUNT_TURN, &[lo, hi]) => Some(u16::from_le_bytes([lo, hi])),
            _ => None,
        }
    }

    /// The world ID of the drop to collect (sender 0075D5D0).
    pub fn pickup(&self) -> Option<u32> {
        self.target(COMPANION_PICKUP)
    }

    /// The world ID of the monster to attack (senders 00AC7440, 00DCF190 and 00880030).
    pub fn attack(&self) -> Option<u32> {
        self.target(COMPANION_ATTACK)
    }

    /// The skill of a fellow pet and the world ID of its target.
    pub fn skill(&self) -> Option<(u32, u32)> {
        let raw: [u8; 8] = self.payload.as_slice().try_into().ok()?;
        let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| raw[at + i]));
        (self.operation == COMPANION_SKILL).then(|| (word(0), word(4)))
    }

    /// Stop and come back (sender 00AC7440).
    pub fn follow(&self) -> bool {
        self.operation == COMPANION_FOLLOW && self.payload.is_empty()
    }

    fn target(&self, operation: u8) -> Option<u32> {
        let target: [u8; 4] = self.payload.as_slice().try_into().ok()?;
        (self.operation == operation).then_some(u32::from_le_bytes(target))
    }

    pub fn movement(&self) -> Option<MovementTarget> {
        if self.operation != 1 || !matches!(self.payload.len(), 4 | 9 | 15) {
            return None;
        }
        let mut data = &self.payload[..];
        let target = MovementTarget::read_from(&mut data, &SerdeContext::default()).ok()?;
        if !data.is_empty() {
            return None;
        }
        match target {
            MovementTarget::Direction { unknown: 0..=1, .. }
            | MovementTarget::TargetLocation {
                region: 0..=0x7fff,
                x: -1920..=3840,
                z: -1920..=3840,
                ..
            }
            | MovementTarget::TargetLocation { region: 0x8000.., .. } => Some(target),
            _ => None,
        }
    }
}

impl ByteSize for CompanionRequest {
    fn byte_size(&self) -> usize {
        5 + self.payload.len()
    }
}
impl Serialize for CompanionRequest {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.vehicle.write_to(writer, ctx)?;
        self.operation.write_to(writer, ctx)?;
        writer.extend_from_slice(&self.payload);
        Ok(())
    }
}
impl Deserialize for CompanionRequest {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let vehicle = u32::read_from(reader, ctx)?;
        let operation = u8::read_from(reader, ctx)?;
        let mut payload = Vec::new();
        reader.read_to_end(&mut payload)?;
        Ok(Self {
            vehicle,
            operation,
            payload,
        })
    }
}

#[derive(Clone, Copy, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB0C5)]
pub enum CompanionResponse {
    #[silkroad(value = 1)]
    Success {
        operation: u8,
        vehicle: u32,
        #[silkroad(when = "operation == COMPANION_PICKUP")]
        item: Option<u32>,
    },
    // 00D998C0 reads the companion before it looks at a zero reason. A zero
    // reason only skips what comes after it.
    #[silkroad(value = 2)]
    Failure {
        operation: u8,
        reason: u16,
        vehicle: u32,
        #[silkroad(when = "operation == COMPANION_PICKUP && reason != 0")]
        item: Option<u32>,
    },
}

/// 70C5, B0C5, 30C8 and 30C9 are shared with pets, so `companions` registers them.
pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<RideRequest>()
        .register_outgoing::<RideResponse>()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn exact<T: Serialize + Deserialize + ByteSize + Packet>(id: u16, value: T, expected: &[u8]) {
        assert_eq!(T::ID, id);
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        value.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(value.byte_size(), expected.len());
        assert_eq!(&bytes[..], expected);
        let mut input = expected;
        let copy = T::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        bytes.clear();
        copy.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], expected);
        assert!(T::read_from(&mut &expected[..expected.len() - 1], &ctx).is_err());
    }

    #[test]
    fn riding_1696_wire_order() {
        let vehicle = 0x01020304;
        exact(
            0x70cb,
            RideRequest {
                mounted: false,
                vehicle,
            },
            &[0, 4, 3, 2, 1],
        );
        exact(
            0xb0cb,
            RideResponse::Success {
                rider: 7,
                mounted: true,
                vehicle,
            },
            &[1, 7, 0, 0, 0, 1, 4, 3, 2, 1],
        );
        exact(0xb0cb, RideResponse::Failure { reason: 0x1803 }, &[2, 3, 24]);
        exact(
            0x30c8,
            RidingInfo {
                vehicle,
                reference: 2191,
                hp: 982,
                max_hp: 983,
                growth: None,
                fellow: None,
                pet: None,
                source: None,
                fellow_source: None,
                inventory_slots: 0,
                items: None,
                cargo_owner: None,
            },
            &[4, 3, 2, 1, 143, 8, 0, 0, 214, 3, 0, 0, 215, 3, 0, 0, 0],
        );
        exact(0x30c9, RidingRemoved { vehicle, operation: 1 }, &[4, 3, 2, 1, 1]);
        exact(
            0xb0c5,
            CompanionResponse::Success { operation: 1, vehicle, item: None },
            &[1, 1, 4, 3, 2, 1],
        );
        exact(
            0xb0c5,
            CompanionResponse::Failure {
                operation: 1,
                reason: 0,
                vehicle,
                item: None,
            },
            &[2, 1, 0, 0, 4, 3, 2, 1],
        );
        exact(
            0xb0c5,
            CompanionResponse::Failure {
                operation: 1,
                reason: 0x1803,
                vehicle,
                item: None,
            },
            &[2, 1, 3, 24, 4, 3, 2, 1],
        );
    }

    #[test]
    fn companion_move_accepts_only_complete_surface_forms() {
        let mut req = CompanionRequest {
            vehicle: 77,
            operation: 1,
            payload: vec![1, 0x5c, 0x61, 0x20, 3, 0xf6, 255, 32, 0],
        };
        assert!(matches!(
            req.movement(),
            Some(MovementTarget::TargetLocation {
                x: 800,
                y: -10,
                z: 32,
                ..
            })
        ));
        // Over the border of the region the client names, but not further than the next one.
        req.payload = vec![1, 0x5c, 0x61, 0xe2, 255, 0xf6, 255, 32, 0];
        assert!(matches!(req.movement(), Some(MovementTarget::TargetLocation { region: 0x615c, x: -30, y: -10, z: 32 })));
        req.payload = vec![1, 0x5c, 0x61, 0, 0x80, 0xf6, 255, 32, 0];
        assert!(req.movement().is_none());
        req.payload = vec![1, 0x5c, 0xe1, 0x20, 3, 0xf6, 255, 32, 0];
        assert!(req.movement().is_none());
        req.payload = vec![1, 1, 0x80, 0x20, 3, 0, 0, 0xf6, 255, 255, 255, 0xe0, 255, 255, 255];
        assert!(matches!(
            req.movement(),
            Some(MovementTarget::TargetLocation { region: 0x8001, x: 800, y: -10, z: -32 })
        ));
        req.payload = vec![0, 1, 0, 4];
        assert!(matches!(
            req.movement(),
            Some(MovementTarget::Direction { angle: 1024, .. })
        ));
        req.operation = 2;
        assert!(req.movement().is_none());
        req.operation = 1;
        req.payload.push(0);
        assert!(req.movement().is_none());
        req.payload = vec![1, 0, 0, 0];
        assert!(req.movement().is_none());
    }
}
