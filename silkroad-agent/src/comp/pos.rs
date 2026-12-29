use crate::sync::Reset;
use bevy::prelude::*;
use cgmath::{MetricSpace, Vector2};
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, LocalPosition};
use silkroad_protocol::movement::{EntityMovementState, MovementDestination, MovementSource, MovementType};

/// A place in whole units. A field region ends at 1920, a dungeon counts from its middle.
fn whole_units(place: LocalPosition) -> (u16, i32, i32, i32) {
    let axis = |value: f32| {
        let value = value.round();
        (if place.0.is_dungeon() { value } else { value.clamp(0.0, 1920.0) }) as i32
    };
    let y = place.1.y.round().clamp(i16::MIN as f32, i16::MAX as f32) as i32;
    (place.0.id(), axis(place.1.x), y, axis(place.1.z))
}

pub(crate) fn destination(place: LocalPosition) -> MovementDestination {
    let (region, x, y, z) = whole_units(place);
    MovementDestination::location(region, x, y, z)
}

pub(crate) fn source(place: LocalPosition) -> MovementSource {
    let axis = |value: f32| {
        let value = (value * 10.).round();
        (if place.0.is_dungeon() { value } else { value.clamp(0.0, 19200.0) }) as i32
    };
    MovementSource::new(place.0.id(), axis(place.1.x), place.1.y, axis(place.1.z))
}

pub(crate) fn seen_moving(movement_type: MovementType, place: LocalPosition) -> EntityMovementState {
    let (region, x, y, z) = whole_units(place);
    EntityMovementState::moving(movement_type, region, x, y, z)
}

/// A separate copy of a map. Things in different copies share coordinates but never meet.
#[derive(Copy, Clone)]
pub(crate) struct Copied {
    /// Never 0 and never used twice while the server runs.
    number: u32,
    /// Where someone in this copy is saved, so that nobody logs in inside one.
    exit: GlobalPosition,
}

impl Copied {
    pub(crate) fn new(number: std::num::NonZeroU32, exit: GlobalPosition) -> Self {
        Self { number: number.get(), exit }
    }
}

// Only one packet owns a position change in this frame. A skill already
// carries its destination in B070, while corrections need a separate B023.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Displacement {
    None,
    Correction,
    /// Replace a predicted route with the final position, even during a skill.
    Interrupted,
    /// At a wall. The client stopped there by itself.
    Wall,
    /// At a wall, and the own client seems to stand somewhere else.
    Lost,
    Dash,
}

#[derive(Component, Copy, Clone)]
pub(crate) struct Position {
    location: GlobalPosition,
    rotation: Heading,
    /// None is the open world. Moves keep it, a teleport replaces the whole position.
    copy: Option<Copied>,
    has_rotated: bool,
    displacement: Displacement,
}

impl Position {
    pub fn new(pos: GlobalPosition, rotation: Heading) -> Self {
        Position {
            location: pos,
            rotation,
            copy: None,
            has_rotated: false,
            displacement: Displacement::None,
        }
    }

    pub(crate) fn inside(mut self, copy: Copied) -> Self {
        self.copy = Some(copy);
        self
    }

    /// Another place in the same copy of the map. Use it for everything that appears next to something.
    pub(crate) fn beside(&self, pos: GlobalPosition, rotation: Heading) -> Self {
        Self { copy: self.copy, ..Self::new(pos, rotation) }
    }

    /// The number of the copy, 0 in the open world.
    pub(crate) fn copy_number(&self) -> u32 {
        self.copy.map_or(0, |copy| copy.number)
    }

    /// Where to save this character.
    pub(crate) fn saved(&self) -> GlobalPosition {
        self.copy.map_or(self.location, |copy| copy.exit)
    }

    /// The squared distance including height. Infinite between copies of a map.
    pub(crate) fn gap_to(&self, other: &Position) -> f32 {
        if self.copy_number() != other.copy_number() {
            return f32::INFINITY;
        }
        self.location.distance2(other.location.0)
    }

    pub fn as_protocol(&self) -> silkroad_protocol::movement::Position {
        let local = self.location.to_local();
        silkroad_protocol::movement::Position {
            region: local.0.id(),
            pos_x: local.1.x,
            pos_y: local.1.y,
            pos_z: local.1.z,
            heading: self.rotation.into(),
        }
    }

    pub fn as_standing(&self) -> EntityMovementState {
        EntityMovementState::Standing {
            movement_type: MovementType::Running,
            unknown: 0,
            angle: self.rotation.into(),
        }
    }

    /// Like `distance_to`, but to a point of something large that stands at `other`.
    pub(crate) fn distance_on_map(&self, other: &Position, point: GlobalLocation) -> f32 {
        if self.copy_number() != other.copy_number() {
            return f32::INFINITY;
        }
        self.location.to_location().0.distance2(point.0)
    }

    /// The squared distance on the ground. Infinite between copies of a map.
    pub fn distance_to(&self, other: &Position) -> f32 {
        if self.copy_number() != other.copy_number() {
            return f32::INFINITY;
        }
        let my_vec2 = Vector2::new(self.location.0.x, self.location.0.z);
        let other_vec2 = Vector2::new(other.location.0.x, other.location.0.z);
        my_vec2.distance2(other_vec2)
    }

    pub fn position(&self) -> GlobalPosition {
        self.location
    }

    pub fn location(&self) -> GlobalLocation {
        self.location.to_location()
    }

    pub fn rotation(&self) -> Heading {
        self.rotation
    }

    pub fn rotate(&mut self, heading: Heading) {
        self.has_rotated = true;
        self.rotation = heading;
    }

    pub fn move_to(&mut self, new_pos: GlobalPosition) {
        self.location = new_pos;
        self.displacement = Displacement::Correction;
    }

    /// Stay here because of a wall. Only the others get the place, see `docs/systems/walls-outdoors.md`.
    pub fn stop_at_wall(&mut self) {
        self.displacement = Displacement::Wall;
    }

    /// The same for a client that has to hear its place again.
    pub(crate) fn stop_lost(&mut self) {
        self.displacement = Displacement::Lost;
    }

    pub fn stopped_at_wall(&self) -> bool {
        matches!(self.displacement, Displacement::Wall | Displacement::Lost)
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.displacement == Displacement::Lost
    }

    pub fn update(&mut self, pos: GlobalPosition, heading: Heading) {
        self.move_to(pos);
        self.rotate(heading);
    }

    pub fn step(&mut self, pos: GlobalPosition, heading: Heading) {
        self.location = pos;
        self.rotation = heading;
    }

    pub fn did_rotate(&self) -> bool {
        self.has_rotated
    }

    pub fn dash_to(&mut self, end: GlobalPosition) {
        let direction = end.to_location().0 - self.location().0;
        self.rotation = Heading::from(direction);
        self.push_to(end);
    }

    /// The hit carries the destination. Preserve the victim's facing and skip
    /// the movement correction that would put them there before impact.
    pub(crate) fn push_to(&mut self, end: GlobalPosition) {
        self.location = end;
        self.has_rotated = false;
        self.displacement = Displacement::Dash;
    }

    pub fn dashed(&self) -> bool {
        self.displacement == Displacement::Dash
    }

    pub fn needs_correction(&self) -> bool {
        matches!(self.displacement, Displacement::Correction | Displacement::Interrupted)
    }

    pub(crate) fn interrupt_route(&mut self) {
        self.displacement = Displacement::Interrupted;
    }

    pub(crate) fn route_interrupted(&self) -> bool {
        self.displacement == Displacement::Interrupted
    }
}

impl Reset for Position {
    fn reset(&mut self) {
        self.displacement = Displacement::None;
        self.has_rotated = false;
    }
}
