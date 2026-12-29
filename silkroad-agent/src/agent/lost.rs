//! Clients that see their own character somewhere else than the server.
//!
//! The client never says where it stands (docs/systems/walls-outdoors.md), so the server can only
//! notice it by clicks that lead nowhere. All limits here are our own.
use bevy::prelude::Component;
use cgmath::MetricSpace;
use silkroad_game_base::GlobalLocation;
use std::time::Duration;

/// In the play test of 28 December 2026 nearly all clicks went less than 65 m far. Those of a lost
/// client began at 180 m.
const FAR: f32 = 1000.;
/// So many refused clicks to far places are enough,
const FAR_REFUSALS: u8 = 2;
/// or so many to any place.
const REFUSALS: u8 = 7;
/// Refusals this close to each other mean that the player got nowhere.
const SAME_PLACE: f32 = 10.;
/// The client repeats a click while the button is down.
const APART: Duration = Duration::from_millis(500);
const PAUSE: Duration = Duration::from_secs(10);

/// The clicks of a player that ended at a wall without getting anywhere.
#[derive(Component)]
pub(crate) struct Refusals {
    at: GlobalLocation,
    all: u8,
    far: u8,
    last: Duration,
    told: Option<Duration>,
}

impl Refusals {
    pub(crate) fn new(at: GlobalLocation) -> Self {
        Self { at, all: 0, far: 0, last: Duration::ZERO, told: None }
    }

    /// A free step. Whoever gets away from the wall is not stuck there.
    pub(crate) fn walked(&mut self, here: GlobalLocation) {
        if self.all > 0 && here.0.distance2(self.at.0) > SAME_PLACE * SAME_PLACE {
            *self = Self { told: self.told, ..Self::new(here) };
        }
    }

    /// Another one, on the way from `here` to `target`. Whether the client has to be told its place.
    pub(crate) fn add(&mut self, here: GlobalLocation, target: GlobalLocation, now: Duration) -> bool {
        self.walked(here);
        if self.all > 0 && now.saturating_sub(self.last) < APART {
            return false;
        }
        self.last = now;
        self.all = self.all.saturating_add(1);
        if here.0.distance2(target.0) > FAR * FAR {
            self.far = self.far.saturating_add(1);
        }
        if self.all == 1 {
            self.at = here;
        }
        if self.far < FAR_REFUSALS && self.all < REFUSALS
            || self.told.is_some_and(|told| now.saturating_sub(told) < PAUSE)
        {
            return false;
        }
        *self = Self { told: Some(now), ..Self::new(here) };
        true
    }
}
