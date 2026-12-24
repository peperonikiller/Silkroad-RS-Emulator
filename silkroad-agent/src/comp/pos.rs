use crate::sync::Reset;
use bevy::prelude::*;
use cgmath::{MetricSpace, Vector2};
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading};
use silkroad_protocol::movement::{EntityMovementState, MovementType};

// Only one packet owns a position change in this frame. A skill already
// carries its destination in B070, while corrections need a separate B023.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Displacement {
    None,
    Correction,
    Dash,
}

#[derive(Component, Copy, Clone)]
pub(crate) struct Position {
    location: GlobalPosition,
    rotation: Heading,
    has_rotated: bool,
    displacement: Displacement,
}

impl Position {
    pub fn new(pos: GlobalPosition, rotation: Heading) -> Self {
        Position {
            location: pos,
            rotation,
            has_rotated: false,
            displacement: Displacement::None,
        }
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

    pub fn distance_to(&self, other: &Position) -> f32 {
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
        self.step(end, Heading::from(direction));
        self.has_rotated = false;
        self.displacement = Displacement::Dash;
    }

    pub fn dashed(&self) -> bool {
        self.displacement == Displacement::Dash
    }

    pub fn needs_correction(&self) -> bool {
        self.displacement == Displacement::Correction
    }
}

impl Reset for Position {
    fn reset(&mut self) {
        self.displacement = Displacement::None;
        self.has_rotated = false;
    }
}
