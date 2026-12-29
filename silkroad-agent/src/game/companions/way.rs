//! How a pet finds its way in a dungeon. It walks one straight leg after the other, and each
//! leg is free of walls. The routing is that of the monsters (`Navmesh::layer_waypoint`).
use super::world::{beside, flat, Active};
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use cgmath::{InnerSpace, Vector2};
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading};
use silkroad_navmesh::collision::OBJECT_VERTICAL_TOLERANCE;
use silkroad_protocol::movement::PlayerMovementResponse;
use std::time::Duration;

// Local choices.
/// Path searches of all pets together in one frame. The others wait for their turn.
pub(super) const SEARCHES: usize = 2;
/// A walking pet searches again after this time, if its goal moved.
const PAUSE: Duration = Duration::from_millis(250);
/// After a search that found nothing.
const PAUSE_WITHOUT_A_WAY: Duration = Duration::from_millis(500);
/// A follower without a way for this long is placed beside its owner.
const HOPELESS: Duration = Duration::from_secs(2);
/// Legs without a view of the goal. More are taken for walking in circles.
const MOST_LEGS: u8 = 40;
/// Stops at a wall in a row. More are taken for no way.
const MOST_STOPS: u8 = 8;

#[derive(Default)]
pub(super) struct Way {
    /// What the pet walks to, behind however many corners.
    goal: Option<GlobalPosition>,
    /// Since when it waits for its turn to search.
    waiting: Option<Duration>,
    turn: bool,
    rest_until: Duration,
    /// Since when no search found a way.
    stuck: Option<Duration>,
    /// Last owner goal, best distance and time of progress through a crowd.
    crowd: Option<(GlobalPosition, f32, Duration)>,
    legs: u8,
    stops: u8,
}

impl Way {
    /// A valid path can still be sealed by a crowd of parked pets. Use the
    /// same timeout as a closed door, only while trying to reach a fixed owner.
    pub(super) fn crowded(&mut self, owner: GlobalPosition, distance: f32, now: Duration) -> bool {
        if let Some((goal, best, since)) = self.crowd {
            if flat(goal, owner) < 12. && same_floor(goal, owner) && distance + 12. > best {
                return now >= since + HOPELESS;
            }
        }
        self.crowd = Some((owner, distance, now));
        false
    }

    pub(super) fn clear_crowd(&mut self) {
        self.crowd = None;
    }

    pub(super) fn is_hopeless(&self, now: Duration) -> bool {
        self.stuck.is_some_and(|since| now >= since + HOPELESS)
    }
}

pub(super) enum Step {
    Go(PlayerMovementResponse),
    /// Keep walking, or wait a moment.
    Stay,
    NoWay,
}

/// The path searches that are left in this frame. Whoever waits longest is next.
#[derive(Default)]
pub(super) struct Searches(usize);

impl Searches {
    pub(super) fn deal<'a>(&mut self, pets: impl Iterator<Item = &'a mut Active>) {
        self.0 = SEARCHES;
        let mut waiting = Vec::new();
        for Active { way, .. } in pets {
            way.turn = false;
            if way.waiting.is_some() {
                waiting.push(way);
            }
        }
        waiting.sort_by_key(|way| way.waiting);
        for way in waiting.into_iter().take(SEARCHES) {
            (way.waiting, way.turn) = (None, true);
            self.0 -= 1;
        }
    }

    fn take(&mut self, way: &mut Way, now: Duration) -> bool {
        if std::mem::take(&mut way.turn) {
            return true;
        }
        if self.0 == 0 {
            way.waiting = Some(now);
            return false;
        }
        self.0 -= 1;
        true
    }
}

fn same_floor(a: GlobalPosition, b: GlobalPosition) -> bool {
    (a.0.y - b.0.y).abs() <= OBJECT_VERTICAL_TOLERANCE
}

impl Active {
    pub(super) fn in_dungeon(&self) -> bool {
        self.position.location().region().is_dungeon()
    }

    /// The place of the owner, if the pet has to go there.
    pub(super) fn follow_in_dungeon(&self, nav: &Navmesh, owner: &Position) -> Option<GlobalPosition> {
        let near = self.destination.is_none()
            && flat(self.position.position(), owner.position()) <= super::world::FOLLOW_FROM
            && !nav.separated(&self.position, owner);
        (!near).then_some(owner.position())
    }

    /// The next leg to `goal`, ending `stop` before it. A goal that moved no more than `slack`
    /// is still the same one.
    pub(super) fn approach(
        &mut self, nav: &Navmesh, goal: GlobalPosition, stop: f32, slack: f32, now: Duration, searches: &mut Searches,
    ) -> Step {
        let here = self.position.position();
        let known = self.way.goal.is_some_and(|old| flat(old, goal) <= slack && same_floor(old, goal));
        if self.destination.is_some() && known || self.way.waiting.is_some() || now < self.way.rest_until {
            return Step::Stay;
        }
        if self.way.stops >= MOST_STOPS {
            self.way.stops = 0;
            return self.no_way(Duration::ZERO, now);
        }
        let region = here.to_location().region();
        let inside = |place: GlobalLocation| place.region() == region;
        let sight = nav.roomy_walk(here, goal.to_location(), inside);
        let leg = if sight.is_some_and(|y| (y - goal.0.y).abs() <= OBJECT_VERTICAL_TOLERANCE) {
            self.way.legs = 0;
            if flat(here, goal) <= stop {
                self.way.stuck = None;
                return Step::Stay;
            }
            let level = GlobalPosition(cgmath::Vector3::new(here.0.x, goal.0.y, here.0.z));
            let end = beside(goal, level, stop).to_location();
            nav.walk(here, end, inside).map_or(goal, |y| end.with_y(y))
        } else {
            if self.way.legs >= MOST_LEGS {
                self.way.legs = 0;
                return self.no_way(Duration::ZERO, now);
            }
            if !searches.take(&mut self.way, now) {
                return Step::Stay;
            }
            let corner = nav.pet_waypoint(here, goal, inside);
            let Some(leg) = corner.and_then(|corner| Some(corner.with_y(nav.walk(here, corner, inside)?))) else {
                return self.no_way(self.way.stuck.unwrap_or(now), now);
            };
            self.way.rest_until = now + PAUSE;
            self.way.legs += 1;
            leg
        };
        (self.way.goal, self.way.stuck) = (Some(goal), None);
        Step::Go(self.head_to(leg))
    }

    fn no_way(&mut self, since: Duration, now: Duration) -> Step {
        self.way.stuck = Some(since);
        self.way.rest_until = now + PAUSE_WITHOUT_A_WAY;
        Step::NoWay
    }

    /// Along the leg on the floor that the pet stands on.
    pub(super) fn step_in_dungeon(&mut self, target: GlobalPosition, seconds: f32, nav: &Navmesh) {
        let here = self.position.position();
        let way = target.to_location().0 - here.to_location().0;
        let reach = self.speed.running_speed * seconds;
        let arrives = way.magnitude2() <= reach * reach;
        if arrives && nav.walk(here, target.to_location(), |_| true).is_some() {
            self.position.step(target, self.position.rotation());
            self.destination = None;
            // The next leg may start at once.
            (self.way.rest_until, self.way.stops) = (Duration::ZERO, 0);
            return;
        }
        let next = if arrives { target.to_location() } else { GlobalLocation(here.to_location().0 + way.normalize_to(reach)) };
        match nav.walk(here, next, |_| true) {
            Some(y) => self.position.step(next.with_y(y), Heading::from(way)),
            // Something closed the way. The next leg starts here.
            None => {
                self.destination = None;
                self.way.stops += 1;
            },
        }
    }
}
