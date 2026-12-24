use cgmath::num_traits::Pow;
use cgmath::{InnerSpace, MetricSpace, Vector2, Vector3};
use silkroad_data::npc_pos::NpcPosition;
use silkroad_definitions::Region;
use std::fmt::{Display, Formatter};
use std::ops::{Add, Deref};

/// Edge of a field region.
const FIELD: f32 = 1920.0;
/// Field regions end here. Region ids from 0x8000 are dungeons.
const FIELDS_END: f32 = 128.0 * FIELD;

/// A dungeon counts from its own origin and reaches about 22,500 units in every
/// direction. Each one gets a square of its own past the last field region, so
/// that global coordinates stay unique. This layout is a local choice and never
/// leaves the server.
const DUNGEON_SQUARE: f32 = 49_152.0;
const DUNGEON_COLUMNS: u16 = 8;
const DUNGEON_COUNT: u16 = 32;
const DUNGEONS_START: f32 = 262_144.0;
/// Every place that belongs to no region.
const NOWHERE: Region = Region::new(0xFFFF);
const NOWHERE_AT: Vector2<f32> = Vector2::new(0.0, 500_000.0);

fn dungeon_centre(region: Region) -> Option<Vector2<f32>> {
    let index = region.id().checked_sub(0x8000).filter(|index| *index < DUNGEON_COUNT)?;
    let (column, row) = (index % DUNGEON_COLUMNS, index / DUNGEON_COLUMNS);
    Some(Vector2::new(
        (f32::from(column) + 0.5) * DUNGEON_SQUARE,
        DUNGEONS_START + (f32::from(row) + 0.5) * DUNGEON_SQUARE,
    ))
}

fn local_to_global(region: Region, x: f32, z: f32) -> Vector2<f32> {
    if !region.is_dungeon() {
        return Vector2::new(x + (region.x() as f32 * FIELD), z + (region.y() as f32 * FIELD));
    }
    let reach = DUNGEON_SQUARE / 2.0;
    match dungeon_centre(region) {
        Some(centre) if x.abs() < reach && z.abs() < reach => centre + Vector2::new(x, z),
        _ => NOWHERE_AT,
    }
}

fn region_at(x: f32, z: f32) -> Region {
    if z < FIELDS_END || z.is_nan() {
        return Region::from_xy((x / FIELD) as u8, (z / FIELD) as u8);
    }
    let (column, row) = ((x / DUNGEON_SQUARE).floor(), ((z - DUNGEONS_START) / DUNGEON_SQUARE).floor());
    let rows = DUNGEON_COUNT / DUNGEON_COLUMNS;
    if (0.0..f32::from(DUNGEON_COLUMNS)).contains(&column) && (0.0..f32::from(rows)).contains(&row) {
        Region::new(0x8000 | (row as u16 * DUNGEON_COLUMNS + column as u16))
    } else {
        NOWHERE
    }
}

fn global_to_local(x: f32, z: f32) -> (Region, Vector2<f32>) {
    let region = region_at(x, z);
    let local = match dungeon_centre(region) {
        Some(centre) => Vector2::new(x, z) - centre,
        None => Vector2::new(x % FIELD, z % FIELD),
    };
    (region, local)
}

#[derive(Copy, Clone)]
pub struct LocalLocation(pub Region, pub Vector2<f32>);

#[derive(Copy, Clone, PartialEq)]
pub struct GlobalLocation(pub Vector2<f32>);

impl Add<Vector2<f32>> for GlobalLocation {
    type Output = Self;

    fn add(self, rhs: Vector2<f32>) -> Self::Output {
        GlobalLocation(self.0 + rhs)
    }
}

impl Deref for GlobalLocation {
    type Target = Vector2<f32>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<GlobalLocation> for LocalLocation {
    fn from(value: GlobalLocation) -> Self {
        value.to_local()
    }
}

impl From<LocalLocation> for GlobalLocation {
    fn from(value: LocalLocation) -> Self {
        value.to_global()
    }
}

impl LocalLocation {
    pub fn to_global(&self) -> GlobalLocation {
        GlobalLocation(local_to_global(self.0, self.1.x, self.1.y))
    }

    pub fn with_y(&self, y: f32) -> LocalPosition {
        LocalPosition(self.0, Vector3::new(self.1.x, y, self.1.y))
    }
}

impl GlobalLocation {
    pub fn to_local(&self) -> LocalLocation {
        let (region, local) = global_to_local(self.0.x, self.0.y);
        LocalLocation(region, local)
    }

    pub fn from_ingame_location(x: f32, z: f32) -> GlobalLocation {
        let x = x * 10.0 + (0x87 as f32 * 1920.0);
        let z = z * 10.0 + (0x5C as f32 * 1920.0);
        GlobalLocation(Vector2::new(x, z))
    }

    pub fn with_y(&self, y: f32) -> GlobalPosition {
        GlobalPosition(Vector3::new(self.0.x, y, self.0.y))
    }

    pub fn point_in_line_with_range(&self, other: GlobalLocation, range: f32) -> GlobalLocation {
        let self_vec = self.0;
        let other_vec = other.0;
        let range_squared = range.pow(2);
        let distance_squared = self_vec.distance2(other_vec);
        if distance_squared <= range_squared {
            return *self;
        }

        let direction = (self_vec - other_vec).normalize();
        let offset = direction * range;
        GlobalLocation(*other + offset)
    }

    pub fn region(&self) -> Region {
        region_at(self.0.x, self.0.y)
    }
}

impl Display for GlobalLocation {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}|{}", self.x, self.y)
    }
}

#[derive(Copy, Clone)]
pub struct LocalPosition(pub Region, pub Vector3<f32>);

impl Display for LocalPosition {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}|{}|{} @ {}", self.1.x, self.1.y, self.1.z, self.0)
    }
}

impl LocalPosition {
    pub fn to_global(&self) -> GlobalPosition {
        let global = local_to_global(self.0, self.1.x, self.1.z);
        GlobalPosition(Vector3::new(global.x, self.1.y, global.y))
    }
}

#[derive(Copy, Clone, PartialEq)]
pub struct GlobalPosition(pub Vector3<f32>);

impl Deref for GlobalPosition {
    type Target = Vector3<f32>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Add<Vector3<f32>> for GlobalPosition {
    type Output = Self;

    fn add(self, rhs: Vector3<f32>) -> Self::Output {
        GlobalPosition(self.0 + rhs)
    }
}

impl Display for GlobalPosition {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}|{}|{}", self.0.x, self.0.y, self.0.z)
    }
}

impl GlobalPosition {
    pub fn to_local(&self) -> LocalPosition {
        let (region, local) = global_to_local(self.0.x, self.0.z);
        LocalPosition(region, Vector3::new(local.x, self.0.y, local.y))
    }

    pub fn region(&self) -> Region {
        region_at(self.0.x, self.0.z)
    }

    pub fn to_location(&self) -> GlobalLocation {
        GlobalLocation(Vector2::new(self.0.x, self.0.z))
    }

    pub fn from_ingame_position(x: f32, y: f32, z: f32) -> GlobalPosition {
        let x = x * 10.0 + (0x87 as f32 * 1920.0);
        let z = z * 10.0 + (0x5C as f32 * 1920.0);
        GlobalPosition(Vector3::new(x, y, z))
    }
}

impl From<GlobalPosition> for LocalPosition {
    fn from(global: GlobalPosition) -> Self {
        global.to_local()
    }
}

impl From<LocalPosition> for GlobalPosition {
    fn from(local: LocalPosition) -> Self {
        local.to_global()
    }
}

#[derive(Copy, Clone, PartialEq)]
pub struct Heading(pub f32);

impl Heading {
    pub fn difference(&self, other: &Heading) -> f32 {
        (other.0 - self.0).abs()
    }
}

impl From<u16> for Heading {
    fn from(heading: u16) -> Self {
        if heading == 0 {
            return Heading(0.);
        }
        let percent = (heading as f32) / (u16::MAX as f32);
        Heading((360. - percent * 360.).rem_euclid(360.0))
    }
}

impl From<Heading> for u8 {
    fn from(heading: Heading) -> Self {
        let norm = heading.0.rem_euclid(360.0);
        if norm == 0.0 {
            return 0;
        }
        let percentage = (360. - norm) / 360.0;
        (percentage * (u8::MAX as f32)).round().clamp(0.0, u8::MAX as f32) as u8
    }
}

impl From<Vector2<f32>> for Heading {
    fn from(value: Vector2<f32>) -> Self {
        if !value.x.is_finite() || !value.y.is_finite() || (value.x == 0.0 && value.y == 0.0) {
            return Heading(0.0);
        }
        let ccw_deg = value.y.atan2(value.x).to_degrees().rem_euclid(360.0);
        Heading((360.0 - ccw_deg).rem_euclid(360.0))
    }
}

impl From<Heading> for u16 {
    fn from(heading: Heading) -> Self {
        let norm = heading.0.rem_euclid(360.0);
        if norm == 0.0 {
            return 0;
        }
        let percentage = (360. - norm) / 360.0;
        (percentage * (u16::MAX as f32)).round().clamp(0.0, u16::MAX as f32) as u16
    }
}

pub trait NpcPosExt {
    fn location(&self) -> LocalPosition;
}

impl NpcPosExt for NpcPosition {
    fn location(&self) -> LocalPosition {
        LocalPosition(self.region.into(), Vector3::new(self.x, self.y, self.z))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use cgmath::Zero;

    #[test]
    pub fn test_convert_global() {
        let global = GlobalLocation::from_ingame_location(6047.0, 1144.0);
        let local = global.to_local();

        assert_eq!(local.0, Region::from(24998));
        assert_eq!(local.1.x, 950.0);
        assert_eq!(local.1.y, 1840.0);
    }

    #[test]
    fn field_coordinates_stay_as_they_were() {
        for id in 0..0x8000u16 {
            let region = Region::new(id);
            for (x, z) in [(0.0, 0.0), (1.5, 960.25), (1919.0, 1919.0)] {
                let old = Vector2::new(x + region.x() as f32 * 1920., z + region.y() as f32 * 1920.);
                let global = LocalLocation(region, Vector2::new(x, z)).to_global();
                assert_eq!(global.0, old);
                let back = global.to_local();
                assert_eq!((back.0, back.1), (region, Vector2::new(old.x % 1920., old.y % 1920.)));
                assert_eq!(global.with_y(3.0).to_local().1, Vector3::new(back.1.x, 3.0, back.1.y));
            }
        }
    }

    #[test]
    fn dungeons_have_signed_coordinates_and_never_overlap() {
        for index in 0..32u16 {
            let region = Region::new(0x8000 | index);
            for (x, z) in [(0.0, 0.0), (-1003.0, 879.0), (22_466.0, -22_466.0), (-24_000.0, 24_000.0)] {
                let global = LocalPosition(region, Vector3::new(x, -11.0, z)).to_global();
                let back = global.to_local();
                assert_eq!((global.region(), back.0), (region, region));
                assert!((back.1 - Vector3::new(x, -11.0, z)).magnitude() < 0.05);
                assert!(global.0.z > 128.0 * 1920.0, "no field region is there");
            }
            // Leaving the square never leads into the neighbour.
            assert_eq!(LocalLocation(region, Vector2::new(30_000.0, 0.0)).to_global().region(), NOWHERE);
        }
        for id in [0x8020u16, 0x9000, 0xFFFF] {
            assert_eq!(LocalLocation(id.into(), Vector2::new(5.0, 5.0)).to_global().region(), NOWHERE);
        }
        assert_eq!(GlobalLocation(Vector2::new(10.0, 250_000.0)).region(), NOWHERE);
        assert_eq!(GlobalLocation(Vector2::new(-10.0, 270_000.0)).region(), NOWHERE);
        assert_eq!(GlobalLocation(Vector2::new(400_000.0, 270_000.0)).region(), NOWHERE);
    }

    #[test]
    pub fn test_point_with_range() {
        let origin = GlobalLocation(Vector2::zero());
        let five_five = GlobalLocation(Vector2::new(5.0, 5.0));
        let target = origin.point_in_line_with_range(five_five, 2.0f32.sqrt());
        assert_eq!(target.x, 4.0f32);
        assert_eq!(target.y, 4.0f32);

        let one_one = GlobalLocation(Vector2::new(1.0, 1.0));
        let target = origin.point_in_line_with_range(one_one, 2.0f32.sqrt());
        assert!((origin.x - target.x).abs() < 0.0001);
        assert!((origin.y - target.y).abs() < 0.0001);

        let far_target = GlobalLocation(Vector2::new(1000.0, 500.0));
        let target = origin.point_in_line_with_range(far_target, 16.0);
        assert!((far_target.distance2(target.0) - 16.0f32.pow(2i32)).abs() < 0.1);
    }

    #[test]
    pub fn test_heading_cardinal_roundtrip() {
        let east: u16 = Heading::from(Vector2::new(1.0, 0.0)).into();
        let north: u16 = Heading::from(Vector2::new(0.0, 1.0)).into();
        let west: u16 = Heading::from(Vector2::new(-1.0, 0.0)).into();
        let south: u16 = Heading::from(Vector2::new(0.0, -1.0)).into();

        assert_eq!(east, 0);
        assert!((north as i32 - 16384).abs() <= 1);
        assert!((west as i32 - 32768).abs() <= 1);
        assert!((south as i32 - 49152).abs() <= 1);
    }
}
