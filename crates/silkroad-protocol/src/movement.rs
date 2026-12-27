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

/// A place in whole units, as 1.696 writes it in 7021, B021 and spawn data (00D87AB0, 009D48B0).
/// A field region has two bytes for each axis. They are signed: on a floor that reaches over the
/// border of its region the client keeps naming that region, with a place before 0 or behind 1920.
/// A dungeon, with bit 15 in its region, counts from its middle and has four bytes, signed too.
#[derive(Copy, Clone, Debug)]
struct Ground {
    region: u16,
    x: i32,
    y: i32,
    z: i32,
}

fn is_dungeon(region: u16) -> bool {
    region & 0x8000 != 0
}

impl ByteSize for Ground {
    fn byte_size(&self) -> usize {
        if is_dungeon(self.region) { 14 } else { 8 }
    }
}

impl Serialize for Ground {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.region.write_to(writer, ctx)?;
        if is_dungeon(self.region) {
            self.x.write_to(writer, ctx)?;
            self.y.write_to(writer, ctx)?;
            self.z.write_to(writer, ctx)
        } else {
            for axis in [self.x, self.y, self.z] {
                (axis.clamp(i16::MIN.into(), i16::MAX.into()) as i16).write_to(writer, ctx)?;
            }
            Ok(())
        }
    }
}

impl Deserialize for Ground {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let region = u16::read_from(reader, ctx)?;
        let (x, y, z) = if is_dungeon(region) {
            (i32::read_from(reader, ctx)?, i32::read_from(reader, ctx)?, i32::read_from(reader, ctx)?)
        } else {
            (
                i16::read_from(reader, ctx)?.into(),
                i16::read_from(reader, ctx)?.into(),
                i16::read_from(reader, ctx)?.into(),
            )
        };
        Ok(Self { region, x, y, z })
    }
}

/// One byte tells whether a place follows. The derive cannot vary the width of a field.
macro_rules! ground_or_heading {
    ($name:ident, $place:ident { $($lead:ident: $kind:ty)? }, $turn:ident { $($field:ident: $type:ty),+ }) => {
        impl ByteSize for $name {
            fn byte_size(&self) -> usize {
                1 + match *self {
                    Self::$place { $($lead,)? region, x, y, z } => {
                        $($lead.byte_size() +)? Ground { region, x, y, z }.byte_size()
                    },
                    Self::$turn { $($lead,)? $($field),+ } => 0 $(+ $lead.byte_size())? $(+ $field.byte_size())+,
                }
            }
        }

        impl Serialize for $name {
            fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
                match *self {
                    Self::$place { $($lead,)? region, x, y, z } => {
                        1u8.write_to(writer, ctx)?;
                        $($lead.write_to(writer, ctx)?;)?
                        Ground { region, x, y, z }.write_to(writer, ctx)
                    },
                    Self::$turn { $($lead,)? $($field),+ } => {
                        0u8.write_to(writer, ctx)?;
                        $($lead.write_to(writer, ctx)?;)?
                        $($field.write_to(writer, ctx)?;)+
                        Ok(())
                    },
                }
            }
        }

        impl Deserialize for $name {
            fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
                reader: &mut T,
                ctx: &SerdeContext,
            ) -> Result<Self, SerializationError> {
                let shape = u8::read_from(reader, ctx)?;
                if shape > 1 {
                    return Err(SerializationError::UnknownVariation(shape.into(), stringify!($name)));
                }
                $(let $lead = <$kind>::read_from(reader, ctx)?;)?
                if shape == 1 {
                    let Ground { region, x, y, z } = Ground::read_from(reader, ctx)?;
                    return Ok(Self::$place { $($lead,)? region, x, y, z });
                }
                Ok(Self::$turn { $($lead,)? $($field: <$type>::read_from(reader, ctx)?),+ })
            }
        }
    };
}

#[derive(Copy, Clone, Debug)]
pub enum MovementTarget {
    TargetLocation { region: u16, x: i32, y: i32, z: i32 },
    Direction { unknown: u8, angle: u16 },
}

ground_or_heading!(MovementTarget, TargetLocation {}, Direction { unknown: u8, angle: u16 });

impl MovementTarget {
    pub fn targetlocation(region: u16, x: impl Into<i32>, y: impl Into<i32>, z: impl Into<i32>) -> Self {
        MovementTarget::TargetLocation { region, x: x.into(), y: y.into(), z: z.into() }
    }

    pub fn direction(unknown: u8, angle: u16) -> Self {
        MovementTarget::Direction { unknown, angle }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum EntityMovementState {
    Moving {
        movement_type: MovementType,
        region: u16,
        x: i32,
        y: i32,
        z: i32,
    },
    Standing {
        movement_type: MovementType,
        unknown: u8,
        angle: u16,
    },
}

ground_or_heading!(
    EntityMovementState,
    Moving { movement_type: MovementType },
    Standing { unknown: u8, angle: u16 }
);

impl EntityMovementState {
    pub fn moving(
        movement_type: MovementType,
        region: u16,
        x: impl Into<i32>,
        y: impl Into<i32>,
        z: impl Into<i32>,
    ) -> Self {
        EntityMovementState::Moving {
            movement_type,
            region,
            x: x.into(),
            y: y.into(),
            z: z.into(),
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

#[derive(Clone, Copy, Debug)]
pub enum MovementDestination {
    Direction { moving: bool, heading: u16 },
    Location { region: u16, x: i32, y: i32, z: i32 },
}

ground_or_heading!(MovementDestination, Location {}, Direction { moving: bool, heading: u16 });

impl MovementDestination {
    pub fn direction(moving: bool, heading: u16) -> Self {
        MovementDestination::Direction { moving, heading }
    }

    pub fn location(region: u16, x: impl Into<i32>, y: impl Into<i32>, z: impl Into<i32>) -> Self {
        MovementDestination::Location { region, x: x.into(), y: y.into(), z: z.into() }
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

/// Where the movement began. `x` and `z` count tenths of a unit, with two bytes in a field region
/// and four in a dungeon. The client chooses the width by the region it stands in itself
/// (00DCC870), so nobody may get this from the other kind of region.
#[derive(Clone, Copy, Debug)]
pub struct MovementSource {
    pub region: u16,
    pub x: i32,
    pub y: f32,
    pub z: i32,
}

impl MovementSource {
    pub fn new(region: u16, x: impl Into<i32>, y: f32, z: impl Into<i32>) -> Self {
        MovementSource { region, x: x.into(), y, z: z.into() }
    }
}

impl ByteSize for MovementSource {
    fn byte_size(&self) -> usize {
        if is_dungeon(self.region) { 14 } else { 10 }
    }
}

impl Serialize for MovementSource {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        let axis = |value: i32, writer: &mut bytes::BytesMut| {
            if is_dungeon(self.region) {
                value.write_to(writer, ctx)
            } else {
                (value.clamp(0, u16::MAX.into()) as u16).write_to(writer, ctx)
            }
        };
        self.region.write_to(writer, ctx)?;
        axis(self.x, writer)?;
        self.y.write_to(writer, ctx)?;
        axis(self.z, writer)
    }
}

impl Deserialize for MovementSource {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        fn axis<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
            region: u16,
            reader: &mut T,
            ctx: &SerdeContext,
        ) -> Result<i32, SerializationError> {
            if is_dungeon(region) { i32::read_from(reader, ctx) } else { Ok(u16::read_from(reader, ctx)?.into()) }
        }
        let region = u16::read_from(reader, ctx)?;
        let x = axis(region, reader, ctx)?;
        let y = f32::read_from(reader, ctx)?;
        Ok(Self { region, x, y, z: axis(region, reader, ctx)? })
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

#[cfg(test)]
fn round_trip<T: Serialize + Deserialize + ByteSize + std::fmt::Debug>(value: T) -> Vec<u8> {
    let ctx = SerdeContext::default();
    let mut bytes = bytes::BytesMut::new();
    value.write_to(&mut bytes, &ctx).unwrap();
    assert_eq!(bytes.len(), value.byte_size());
    let mut rest = &bytes[..];
    let back = T::read_from(&mut rest, &ctx).unwrap();
    assert!(rest.is_empty());
    assert_eq!(format!("{back:?}"), format!("{value:?}"));
    assert!(T::read_from(&mut &bytes[..bytes.len() - 1], &ctx).is_err());
    bytes.to_vec()
}

#[test]
fn field_regions_keep_their_short_coordinates() {
    let walk = PlayerMovementRequest { kind: MovementTarget::targetlocation(25000, 1090, -32, 1369) };
    assert_eq!(round_trip(walk), [1, 0xA8, 0x61, 0x42, 0x04, 0xE0, 0xFF, 0x59, 0x05]);
    // From the official client in the shipwreck. It stood 13 units east of the border and kept its region.
    let over = [1, 0xF3, 0x72, 0xE2, 0xFF, 0xF6, 0xFC, 0xC3, 0x03];
    let read = PlayerMovementRequest::read_from(&mut &over[..], &SerdeContext::default()).unwrap();
    assert!(matches!(read.kind, MovementTarget::TargetLocation { region: 29427, x: -30, y: -778, z: 963 }), "{read:?}");
    assert_eq!(round_trip(read), over);
    let turn = PlayerMovementRequest { kind: MovementTarget::direction(1, 0x1234) };
    assert_eq!(round_trip(turn), [0, 1, 0x34, 0x12]);
    let answer = PlayerMovementResponse::new(
        7,
        MovementDestination::location(25001, 20, -32, 1162),
        Some(MovementSource::new(25000, 10500, -32., 11620)),
    );
    assert_eq!(round_trip(answer), [
        7, 0, 0, 0, 1, 0xA9, 0x61, 20, 0, 0xE0, 0xFF, 0x8A, 0x04, 1, 0xA8, 0x61, 0x04, 0x29, 0, 0, 0, 0xC2, 0x64, 0x2D,
    ]);
    let stop = PlayerMovementResponse::new(7, MovementDestination::direction(false, 0x1234), None);
    assert_eq!(round_trip(stop), [7, 0, 0, 0, 0, 0, 0x34, 0x12, 0]);
    let seen = EntityMovementState::moving(MovementType::Running, 25001, 20, -32, 1162);
    assert_eq!(round_trip(seen), [1, 1, 0xA9, 0x61, 20, 0, 0xE0, 0xFF, 0x8A, 0x04]);
    let still = EntityMovementState::standing(MovementType::Walking, 3, 0x1234);
    assert_eq!(round_trip(still), [0, 0, 3, 0x34, 0x12]);
}

#[test]
fn dungeons_use_signed_coordinates_of_four_bytes() {
    let walk = PlayerMovementRequest { kind: MovementTarget::targetlocation(0x8001, 1011, -1, -862) };
    assert_eq!(round_trip(walk), [1, 0x01, 0x80, 0xF3, 0x03, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xA2, 0xFC, 0xFF, 0xFF]);
    let answer = PlayerMovementResponse::new(
        7,
        MovementDestination::location(0x8005, -20_000, 549, 20_000),
        Some(MovementSource::new(0x8005, -200_000, 549., 10)),
    );
    assert_eq!(round_trip(answer), [
        7, 0, 0, 0, 1, 0x05, 0x80, 0xE0, 0xB1, 0xFF, 0xFF, 0x25, 0x02, 0, 0, 0x20, 0x4E, 0, 0, 1, 0x05, 0x80, 0xC0, 0xF2,
        0xFC, 0xFF, 0, 0x40, 0x09, 0x44, 10, 0, 0, 0,
    ]);
    let seen = EntityMovementState::moving(MovementType::Running, 0x8001, -3, 0, 5);
    assert_eq!(round_trip(seen), [1, 1, 0x01, 0x80, 0xFD, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 5, 0, 0, 0]);
    assert!(MovementTarget::read_from(&mut &[2u8, 0, 0, 0][..], &SerdeContext::default()).is_err());
}
