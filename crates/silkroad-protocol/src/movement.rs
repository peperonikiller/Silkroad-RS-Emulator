use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;
use std::fmt::{Display, Formatter};

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum MovementType {
    #[silkroad(value = 1)]
    Running,
    #[silkroad(value = 0)]
    Walking,
}

#[derive(Copy, Clone, Serialize, Deserialize, ByteSize, Debug)]
pub enum MovementTarget {
    #[silkroad(value = 1)]
    TargetLocation { region: u16, x: u16, y: i16, z: u16 },
    #[silkroad(value = 0)]
    Direction { unknown: u8, angle: u16 },
}

impl MovementTarget {
    pub fn targetlocation(region: u16, x: u16, y: i16, z: u16) -> Self {
        MovementTarget::TargetLocation { region, x, y, z }
    }

    pub fn direction(unknown: u8, angle: u16) -> Self {
        MovementTarget::Direction { unknown, angle }
    }
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum EntityMovementState {
    #[silkroad(value = 1)]
    Moving {
        movement_type: MovementType,
        region: u16,
        x: u16,
        y: i16,
        z: u16,
    },
    #[silkroad(value = 0)]
    Standing {
        movement_type: MovementType,
        unknown: u8,
        angle: u16,
    },
}

impl EntityMovementState {
    pub fn moving(movement_type: MovementType, region: u16, x: u16, y: i16, z: u16) -> Self {
        EntityMovementState::Moving {
            movement_type,
            region,
            x,
            y,
            z,
        }
    }

    pub fn standing(movement_type: MovementType, unknown: u8, angle: u16) -> Self {
        EntityMovementState::Standing {
            movement_type,
            unknown,
            angle,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, ByteSize, Debug)]
pub enum MovementDestination {
    #[silkroad(value = 0)]
    Direction { moving: bool, heading: u16 },
    #[silkroad(value = 1)]
    Location { region: u16, x: u16, y: i16, z: u16 },
}

impl MovementDestination {
    pub fn direction(moving: bool, heading: u16) -> Self {
        MovementDestination::Direction { moving, heading }
    }

    pub fn location(region: u16, x: u16, y: i16, z: u16) -> Self {
        MovementDestination::Location { region, x, y, z }
    }
}

#[derive(Serialize, ByteSize, Copy, Clone, Deserialize, Debug)]
pub struct Position {
    pub region: u16,
    pub pos_x: f32,
    pub pos_y: f32,
    pub pos_z: f32,
    pub heading: u16,
}

impl Position {
    pub fn new(region: u16, pos_x: f32, pos_y: f32, pos_z: f32, heading: u16) -> Self {
        Position {
            region,
            pos_x,
            pos_y,
            pos_z,
            heading,
        }
    }
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize, ByteSize)]
pub struct Location {
    pub region: u16,
    pub pos_x: f32,
    pub pos_y: f32,
    pub pos_z: f32,
}

impl Display for Location {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} @ ({}|{}|{})", self.region, self.pos_x, self.pos_y, self.pos_z)
    }
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub struct MovementSource {
    pub region: u16,
    pub x: u16,
    pub y: f32,
    pub z: u16,
}

impl MovementSource {
    pub fn new(region: u16, x: u16, y: f32, z: u16) -> Self {
        MovementSource { region, x, y, z }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, ByteSize, Packet, Debug)]
/// Local extension. The server owns speeds and broadcasts mode changes with 0x30BF.
#[packet(opcode = 0x7F31)]
pub struct SetMovementMode {
    pub mode: MovementType,
}

// 1.696 uses 704F for stance changes. Successful changes arrive through
// 30BF state updates; its B04F handler expects errors only.
#[derive(Clone, Copy, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x704F)]
pub struct StanceRequest {
    pub action: u8,
}

impl StanceRequest {
    pub fn pace(self) -> Option<MovementType> {
        match self.action {
            2 => Some(MovementType::Walking),
            3 => Some(MovementType::Running),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7021)]
pub struct PlayerMovementRequest {
    pub kind: MovementTarget,
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0xB021)]
pub struct PlayerMovementResponse {
    pub player_id: u32,
    pub destination: MovementDestination,
    pub source_position: Option<MovementSource>,
}

impl PlayerMovementResponse {
    pub fn new(player_id: u32, destination: MovementDestination, source_position: Option<MovementSource>) -> Self {
        PlayerMovementResponse {
            player_id,
            destination,
            source_position,
        }
    }
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0xB023)]
pub struct EntityMovementInterrupt {
    pub entity_id: u32,
    pub position: Position,
}

#[derive(Clone, Copy, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7023)]
pub struct StopMovement {
    pub heading: u16,
}

// 1.696 sends the final facing only (00D89740). Normalize into the same
// input stream so a move and a stop in one tick keep their receive order.
impl From<StopMovement> for PlayerMovementRequest {
    fn from(stop: StopMovement) -> Self {
        Self { kind: MovementTarget::Direction { unknown: 0, angle: stop.heading } }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7024)]
pub struct Rotation {
    pub heading: u16,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x30D0)]
pub struct ChangeSpeed {
    pub entity: u32,
    pub walk_speed: f32,
    pub running_speed: f32,
}

pub trait MovementPacketRegistryExt {
    fn register_movement_packets(self) -> Self;
}

impl MovementPacketRegistryExt for PacketRegistryBuilder {
    fn register_movement_packets(self) -> Self {
        self.register::<PlayerMovementRequest>()
            .register::<StopMovement>()
            .register::<SetMovementMode>()
            .register_incoming::<StanceRequest>()
            .register::<Rotation>()
            .register::<PlayerMovementResponse>()
            .register::<EntityMovementInterrupt>()
            .register::<ChangeSpeed>()
    }
}

#[test]
fn official_stance_codes_are_not_rust_mode_discriminants() {
    let ctx = SerdeContext::default();
    for (action, expected) in [(2, Some(MovementType::Walking)), (3, Some(MovementType::Running)), (4, None)] {
        let bytes = [action];
        let request = StanceRequest::read_from(&mut &bytes[..], &ctx).unwrap();
        assert_eq!(request.pace(), expected);
    }
}

#[test]
fn stop_movement_preserves_full_heading_and_consumes_two_bytes() {
    assert_eq!(StopMovement::ID, 0x7023);
    let ctx = SerdeContext::default();
    let mut bytes = &[0x34, 0xfe][..];
    let stop = StopMovement::read_from(&mut bytes, &ctx).unwrap();
    assert!(bytes.is_empty());
    assert!(matches!(PlayerMovementRequest::from(stop).kind,
        MovementTarget::Direction { unknown: 0, angle: 0xfe34 }));
    assert!(StopMovement::read_from(&mut &[0x34][..], &ctx).is_err());
}
