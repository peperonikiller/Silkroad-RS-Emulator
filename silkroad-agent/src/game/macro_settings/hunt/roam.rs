//! Short, interruptible strides. A fresh bearing each decision and progressively
//! shorter alternatives let a hunter leave a corner without crossing the circle.
use super::Position;
use crate::ext::Navmesh;
use crate::world::monster_data::is_town;
use cgmath::{MetricSpace, Vector2};
use silkroad_game_base::{GlobalLocation, GlobalPosition};

pub(super) fn point(
    nav: &Navmesh,
    at: &Position,
    center: &Position,
    radius2: f32,
    seed: f32,
) -> Option<GlobalPosition> {
    let origin = at.location();
    let region = origin.region();
    let allowed = |p: GlobalLocation| {
        p.0.distance2(center.location().0) <= radius2
            && if region.is_dungeon() {
                p.region() == region
            } else {
                !p.region().is_dungeon() && !is_town(p.region())
            }
    };
    for i in 0..18 {
        let angle = seed * std::f32::consts::TAU + i as f32 * 2.399963;
        let len = radius2.sqrt().min(140.) * [0.95, 0.55, 0.22][i / 6];
        let p = GlobalLocation(origin.0 + Vector2::new(angle.sin(), angle.cos()) * len);
        if !allowed(p) {
            continue;
        }
        if let Some(y) = nav.raider_walk(at.position(), p, allowed) {
            let next = p.with_y(y);
            if nav.clear_segment(at, next, allowed)
                && crate::game::caves::zone_at(&Position::new(next, at.rotation()), nav).is_none()
            {
                return Some(next);
            }
        }
    }
    None
}
