//! Web hunts keep their queued attack while walking around field obstacles.
use super::{
    route::{Grid, Route},
    Run,
};
use crate::agent::state::{MovementTarget, Moving};
use crate::comp::pos::Position;
use crate::ext::Navmesh;
use crate::world::monster_data::is_town;
use bevy::prelude::Entity;
use cgmath::MetricSpace;
use silkroad_game_base::{GlobalLocation, GlobalPosition};
use std::{collections::HashMap, time::Duration};

#[derive(Default)]
pub(super) struct Pursuit {
    active: Option<Box<Chase>>,
    pub(super) unreachable: HashMap<Entity, Duration>,
}

struct Chase {
    target: Entity,
    aim: GlobalLocation,
    route: Route,
    leg: Option<GlobalPosition>,
    anchor: GlobalLocation,
    progressed: Duration,
    started: Duration,
}

pub(crate) enum Approach {
    Attack,
    Walk(GlobalPosition),
    KeepWalking,
    Planning,
    Skip,
}

impl Run {
    #[cfg(test)]
    pub(crate) fn chasing_for_test(center: Position, target: Entity, radius: u32) -> Self {
        let mut run = Run::new(center);
        run.plan = Some(super::Plan {
            radius,
            ..Default::default()
        });
        run.last = Some((target, Duration::ZERO));
        run
    }

    /// Only take over an attack requested by this hunt. A Run component is also
    /// present on players who have never used the website.
    pub(crate) fn approach(
        &mut self,
        nav: &Navmesh,
        from: &Position,
        target: Entity,
        at: &Position,
        range: f32,
        moving: Option<&Moving>,
        now: Duration,
        budget: &mut Duration,
    ) -> Option<Approach> {
        let plan = self.plan.as_ref()?;
        if self.trip.is_some() || !self.last.is_some_and(|(e, _)| e == target) {
            return None;
        }
        if !super::dungeon::same_map(&self.center, from)
            || !super::dungeon::visible(Some(nav), from, at)
        {
            self.pursuit.active = None;
            self.last = None;
            return Some(Approach::Skip);
        }
        let center = self.center.location();
        let radius2 = (plan.radius as f32 * 10.).powi(2);
        let allowed = |p: GlobalLocation| p.0.distance2(center.0) <= radius2 && !is_town(p.region());
        let pos = from.position();
        let aim = at.location();
        let pursuit = &mut self.pursuit;
        let in_reach = from.distance_to(at) <= range * range
            && if pos.region().is_dungeon() {
                nav.clear_segment(from, at, allowed)
            } else {
                nav.raider_walk(pos, aim, allowed).is_some()
            };
        if allowed(aim) && in_reach {
            pursuit.active = None;
            self.state = "Attacking";
            return Some(Approach::Attack);
        }
        if pursuit.active.as_ref().is_some_and(|c| c.target != target) {
            pursuit.active = None;
        }
        let chase = pursuit.active.get_or_insert_with(|| {
            Box::new(Chase {
                target,
                aim,
                route: Route::default(),
                leg: None,
                anchor: from.location(),
                progressed: now,
                started: now,
            })
        });
        let step = if !allowed(aim) {
            Approach::Skip
        } else {
            chase.advance(nav, pos, at, range, moving, now, budget, allowed)
        };
        match step {
            Approach::Skip => {
                pursuit.active = None;
                pursuit.unreachable.insert(target, now + Duration::from_secs(10));
                self.last = None;
                self.state = "Skipping unreachable monster";
            },
            Approach::Attack => self.state = "Attacking",
            Approach::Planning => self.state = "Finding a way around an obstacle",
            Approach::Walk(_) | Approach::KeepWalking => self.state = "Approaching monster",
        }
        Some(step)
    }
}

impl Chase {
    fn advance(
        &mut self,
        nav: &Navmesh,
        pos: GlobalPosition,
        at: &Position,
        range: f32,
        moving: Option<&Moving>,
        now: Duration,
        budget: &mut Duration,
        allowed: impl Fn(GlobalLocation) -> bool + Copy,
    ) -> Approach {
        let here = pos.to_location();
        if here.0.distance2(self.anchor.0) >= 10. * 10. {
            self.anchor = here;
            self.progressed = now;
        }
        // A stride can still fail (a gate closes or a cart tethers the owner).
        // Do not let requeued skill requests restart the stall timer.
        if now.saturating_sub(self.progressed) >= Duration::from_secs(4)
            || now.saturating_sub(self.started) >= Duration::from_secs(45)
        {
            return Approach::Skip;
        }
        if self.aim.0.distance2(at.location().0) > 20. * 20. {
            self.aim = at.location();
            self.leg = None;
            self.route = Route::default();
        }
        if self
            .leg
            .is_some_and(|leg| moving.is_some_and(|m| m.parameter == MovementTarget::Location(leg)))
        {
            return Approach::KeepWalking;
        }
        self.leg = None;
        let next = if pos.region().is_dungeon() {
            if budget.is_zero() {
                return Approach::Planning;
            }
            let start = std::time::Instant::now();
            let next = nav.next_waypoint(pos, at.position(), allowed);
            *budget = budget.saturating_sub(start.elapsed());
            let Some(point) = next else {
                return Approach::Skip;
            };
            let Some(y) = nav.walk(pos, point, allowed) else {
                return Approach::Skip;
            };
            point.with_y(y)
        } else {
            match self.route.next_where(nav, pos, self.aim, budget, allowed, Grid::Combat) {
                Ok(Some(step)) => step,
                Ok(None) => return Approach::Planning,
                Err(_) => return Approach::Skip,
            }
        };
        // Shorten only the last, unobstructed leg. Cutting a corner off an
        // intermediate waypoint puts the player back against the same tree.
        let mut leg = next;
        if next.to_location().0 == self.aim.0 {
            let stop = here.point_in_line_with_range(self.aim, (range - 5.).max(5.));
            if stop.0.distance2(here.0) >= 1. {
                let floor = if pos.region().is_dungeon() {
                    nav.walk(pos, stop, allowed)
                } else {
                    nav.raider_walk(pos, stop, allowed)
                };
                if let Some(y) = floor {
                    leg = stop.with_y(y);
                }
            }
            self.aim = at.location();
        }
        self.leg = Some(leg);
        Approach::Walk(leg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector3;
    use silkroad_game_base::Heading;

    fn at(x: f32, z: f32) -> Position {
        Position::new(GlobalPosition(Vector3::new(10_000. + x, 0., 10_000. + z)), Heading(0.))
    }

    #[test]
    fn pursuit_replans_for_moving_monsters_and_skips_stalled_ones() {
        let here = at(0., 0.);
        let nav = Navmesh::flat_for_test(here.location().region());
        let mob = Entity::PLACEHOLDER;
        let mut run = Run::chasing_for_test(here, mob, 30);
        let mut budget = Duration::from_secs(1);
        let mut step = |x, z, moving: Option<&Moving>, time| {
            run.approach(
                &nav,
                &here,
                mob,
                &at(x, z),
                50.,
                moving,
                Duration::from_secs(time),
                &mut budget,
            )
            .unwrap()
        };
        let Approach::Walk(dest) = step(200., 0., None, 0) else {
            panic!("expected direct approach")
        };
        assert_eq!(dest.0, at(155., 0.).position().0);
        let walking = Moving::new(MovementTarget::Location(dest));
        assert!(matches!(step(200., 0., Some(&walking), 1), Approach::KeepWalking));
        assert!(matches!(step(0., 200., Some(&walking), 2), Approach::Walk(p) if p == at(0.,155.).position()));
        assert!(matches!(step(0., 200., None, 4), Approach::Skip));
        assert_eq!(run.pursuit.unreachable[&mob], Duration::from_secs(14));
        assert!(run.last.is_none());
        assert!(run
            .approach(&nav, &here, mob, &here, 50., None, Duration::ZERO, &mut budget)
            .is_none());
    }

    #[test]
    fn pursuit_never_leaves_the_hunt_circle_to_go_around_a_wall() {
        let here = at(0., 0.);
        let mut nav = Navmesh::flat_for_test(here.location().region());
        nav.close(crate::ext::Gates::Fortress, vec![crate::ext::Door::new(
            at(50., 0.).position(),
            0.,
            [-10., 10., -110., 110.],
        )]);
        let mob = Entity::PLACEHOLDER;
        let mut run = Run::chasing_for_test(here, mob, 10);
        let mut step = |mut budget| {
            run.approach(&nav, &here, mob, &at(90., 0.), 20., None, Duration::ZERO, &mut budget)
                .unwrap()
        };
        assert!(matches!(step(Duration::ZERO), Approach::Planning));
        for _ in 0..100 {
            match step(Duration::from_millis(3)) {
                Approach::Planning => continue,
                Approach::Skip => return,
                _ => panic!("no safe path inside this circle"),
            }
        }
        panic!("unreachable target did not release");
    }

    #[test]
    #[ignore = "Requires isolated 1.696 Data.pk2"]
    fn packed_field_pursuit() {
        let data = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_DATA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        let nav = Navmesh::from(
            silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |r| {
                let n = u16::from(r);
                (159..=162).contains(&(n % 256)) && (92..=95).contains(&(n / 256))
            })
            .unwrap(),
        );
        let field = |x: f32, z: f32| {
            let p = GlobalLocation(cgmath::Vector2::new((x + 135. * 192.) * 10., (z + 92. * 192.) * 10.));
            Some(Position::new(p.with_y(nav.walkable_height(p)?), Heading(0.)))
        };
        let mut checked = 0;
        let mut reached = 0;
        for i in 0..400 {
            let x = 4930. + (i % 20) as f32 * 6.;
            let z = 275. + (i / 20) as f32 * 6.;
            let (Some(start), Some(end)) = (field(x, z), field(x + 28., z)) else {
                continue;
            };
            if nav.raider_walk(start.position(), end.location(), |_| true).is_some()
                || nav.trapped(start.position())
                || nav.trapped(end.position())
            {
                continue;
            }
            checked += 1;
            let mob = Entity::PLACEHOLDER;
            let mut run = Run::chasing_for_test(start, mob, 40);
            let mut here = start;
            for tick in 0..100 {
                let mut budget = Duration::from_millis(3);
                let now = Duration::from_millis(tick * 50);
                match run
                    .approach(&nav, &here, mob, &end, 45., None, now, &mut budget)
                    .unwrap()
                {
                    Approach::Planning => continue,
                    Approach::Walk(p) => {
                        assert_eq!(nav.raider_walk(here.position(), p.to_location(), |_| true), Some(p.0.y));
                        here = Position::new(p, Heading(0.));
                        assert!(here.distance_to(&start) <= 400. * 400.);
                    },
                    Approach::Attack => {
                        assert!(here.distance_to(&end) <= 45. * 45.);
                        assert!(nav.raider_walk(here.position(), end.location(), |_| true).is_some());
                        reached += 1;
                        break;
                    },
                    Approach::Skip => break,
                    Approach::KeepWalking => unreachable!(),
                }
            }
            if checked == 20 {
                break;
            }
        }
        println!("Reached {reached} of {checked} obstructed monster positions");
        assert!(reached >= 3);
    }
}
