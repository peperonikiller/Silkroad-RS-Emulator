//! Native 1.696 riding vehicles and companion scrolls. The owner packet
//! varies by COS subtype. Cargo and nonempty COS inventories are unsupported.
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

#[derive(Clone, Debug, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x30C8)]
pub struct RidingInfo {
    pub vehicle: u32,
    pub reference: u32,
    pub hp: u32,
    pub max_hp: u32,
    #[silkroad(when = "crate::spawn::is_attack_pet(reference)")]
    pub growth: Option<PetGrowth>,
    #[silkroad(when = "crate::spawn::is_companion(reference)")]
    pub pet: Option<PetInfo>,
    // This server transfers loot directly to the player. No COS bag follows.
    pub inventory_slots: u8,
    #[silkroad(when = "crate::spawn::is_companion(reference)")]
    pub source: Option<PetSource>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetGrowth {
    pub experience: u64,
    pub level: u8,
    pub satiety: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetInfo {
    pub settings: u32,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct PetSource {
    pub owner: u32,
    pub slot: u8,
}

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

// Multiple unrelated companion actions share this envelope. Only decode
// movement inside an exact-length, surface-world command.
#[derive(Clone, Debug, Packet)]
#[packet(opcode = 0x70C5)]
pub struct CompanionRequest {
    pub vehicle: u32,
    pub operation: u8,
    pub payload: Vec<u8>,
}

impl CompanionRequest {
    pub fn movement(&self) -> Option<MovementTarget> {
        if self.operation != 1 || !matches!(self.payload.len(), 4 | 9) {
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
                x: 0..=1920,
                z: 0..=1920,
                ..
            } => Some(target),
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
    Success { operation: u8, vehicle: u32 },
    #[silkroad(value = 2)]
    Failure {
        operation: u8,
        reason: u16,
        #[silkroad(when = "reason != 0")]
        vehicle: Option<u32>,
    },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<RideRequest>()
        .register_incoming::<CompanionRequest>()
        .register_incoming::<DismissPet>()
        .register_outgoing::<DismissPetResult>()
        .register_outgoing::<RideResponse>()
        .register_outgoing::<CompanionResponse>()
        .register_outgoing::<RidingInfo>()
        .register_outgoing::<RidingRemoved>()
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
                pet: None,
                source: None,
                inventory_slots: 0,
            },
            &[4, 3, 2, 1, 143, 8, 0, 0, 214, 3, 0, 0, 215, 3, 0, 0, 0],
        );
        exact(0x30c9, RidingRemoved { vehicle, operation: 1 }, &[4, 3, 2, 1, 1]);
        exact(
            0xb0c5,
            CompanionResponse::Success { operation: 1, vehicle },
            &[1, 1, 4, 3, 2, 1],
        );
        exact(
            0xb0c5,
            CompanionResponse::Failure {
                operation: 1,
                reason: 0,
                vehicle: None,
            },
            &[2, 1, 0, 0],
        );
        exact(
            0xb0c5,
            CompanionResponse::Failure {
                operation: 1,
                reason: 0x1803,
                vehicle: Some(vehicle),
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
        req.payload[2] |= 128;
        assert!(req.movement().is_none());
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
