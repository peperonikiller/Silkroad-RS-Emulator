//! Whether the 1.696 client would stop on a short way over the field.
//!
//! Read from the client. Terrain (`010D8330`): an edge between two cells or
//! two regions stops everybody if one of its low two bits is set (`010D7260`,
//! `010D7270`), in both directions. Whoever stands on an object walks on its
//! triangles instead, and the terrain below does not count.
//!
//! Objects: from outside (`010D2560`) an outline with bit `10` is not there at
//! all, one with bit `01` is a wall, and any other leads onto the object. On
//! the object (`010D2040`) an outline with bit `02` or `10` is a wall and any
//! other leads off it. An inner line stops who comes from its first triangle
//! with bit `02`, and from its second one with bit `01`.

use crate::collision::{segments_intersect_2d, triangle_height_xz, world_to_object_local, OBJECT_VERTICAL_TOLERANCE};
use crate::object::Object;
use mint::Vector3;
use sr_formats::jmxvbms::NavMesh;
use sr_formats::jmxvnvm::{CollisionFlag, JmxNvm};
use std::collections::HashMap;
use std::sync::Arc;

const INNER: u8 = 0x04;
const NOT_THERE: u8 = 0x10;
/// Crossings this close to the last one are the same corner.
const STEP: f32 = 1e-4;

/// One nav mesh in its place, with the way in its own coordinates.
struct Placed<'a> {
    nav: &'a NavMesh,
    base: f32,
    from: (f32, f32),
    to: (f32, f32),
}

impl Placed<'_> {
    fn vertex(&self, index: u16) -> Option<Vector3<f32>> {
        self.nav.vertices.get(usize::from(index)).map(|vertex| vertex.0)
    }

    /// The triangle under the start next to this height, and its height.
    fn standing(&self, y: f32) -> Option<(u16, f32)> {
        let mut best: Option<(u16, f32)> = None;
        for (index, (face, ..)) in self.nav.ground.iter().enumerate() {
            let [Some(a), Some(b), Some(c)] = face.0.map(|vertex| self.vertex(vertex)) else { continue };
            let Some(height) = triangle_height_xz(a, b, c, self.from.0, self.from.1) else { continue };
            let height = self.base + height;
            if (height - y).abs() <= OBJECT_VERTICAL_TOLERANCE
                && best.is_none_or(|(_, known)| (height - y).abs() < (known - y).abs())
            {
                best = Some((index as u16, height));
            }
        }
        best
    }

    /// The height of this triangle at the end of the way.
    fn height(&self, cell: u16) -> Option<f32> {
        let [Some(a), Some(b), Some(c)] = self.nav.ground.get(usize::from(cell))?.0 .0.map(|vertex| self.vertex(vertex))
        else {
            return None;
        };
        triangle_height_xz(a, b, c, self.to.0, self.to.1).map(|height| self.base + height)
    }

    /// Where the way crosses a line and the height of the line there.
    fn crossing(&self, line: &sr_formats::jmxvbms::ObjectLines) -> Option<(f32, f32)> {
        let (a, b) = (self.vertex(line.vertex_source)?, self.vertex(line.vertex_destination)?);
        let ((x, z), t) = segments_intersect_2d(self.from, self.to, (a.x, a.z), (b.x, b.z))?;
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let along = ((x - a.x) * dx + (z - a.z) * dz) / (dx * dx + dz * dz).max(f32::EPSILON);
        Some((t, self.base + a.y + (b.y - a.y) * along))
    }
}

/// Where a short way ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stride {
    /// At a wall.
    Blocked,
    /// On an object, at this height.
    Object(f32),
    /// On the terrain.
    Ground,
    /// Nothing is known about this region.
    Unknown,
}

/// What the way meets first after `after`.
enum Meets {
    Wall,
    Enters { mesh: usize, cell: u16 },
}

/// `from` and `to` are places in the region of `mesh`. `to` may lie a little
/// outside of it.
pub fn stride(
    mesh: &JmxNvm, objects: &HashMap<u32, Arc<Object>>, cells: [Option<usize>; 2], terrain: Option<f32>,
    from: (f32, f32, f32), to: (f32, f32),
) -> Stride {
    let placed = place(mesh, objects, cells, from, to);
    let edges = mesh.nav_cell_links.iter().map(|link| (link.line_flag, link.min, link.max))
        .chain(mesh.nav_region_links.iter().map(|link| (link.line_flag, link.min, link.max)))
        .map(|(flag, a, b)| (flag, (a.x, a.y), (b.x, b.y)));
    walk(edges, &placed, terrain, from, to)
}

/// The objects that these cells name, as the client looks them up.
fn place<'a>(
    mesh: &JmxNvm, objects: &'a HashMap<u32, Arc<Object>>, cells: [Option<usize>; 2], from: (f32, f32, f32), to: (f32, f32),
) -> Vec<Placed<'a>> {
    let start = (from.0, from.2);
    let mut entries: Vec<u16> =
        cells.into_iter().flatten().filter_map(|cell| mesh.nav_cells.get(cell)).flat_map(|cell| &*cell.entries).copied().collect();
    entries.sort_unstable();
    entries.dedup();
    let mut placed = Vec::new();
    for entry in entries.iter().filter_map(|&index| mesh.nav_entries.get(usize::from(index))) {
        if !entry.collision_flag.contains(CollisionFlag::HAS_COLLISION) {
            continue;
        }
        let local = |(x, z): (f32, f32)| {
            let (x, _, z) = world_to_object_local(entry.position, entry.yaw, x, from.1, z);
            (x, z)
        };
        let Some(object) = objects.get(&entry.id) else { continue };
        placed.extend(object.nav_meshes().into_iter().map(|nav| Placed {
            nav, base: entry.position.y, from: local(start), to: local(to),
        }));
    }
    placed
}

/// The nearest floor carries the walker: an object and its triangle, or the terrain.
fn floor(placed: &[Placed], terrain: Option<f32>, y: f32) -> Option<(usize, u16)> {
    placed
        .iter()
        .enumerate()
        .filter_map(|(index, mesh)| mesh.standing(y).map(|(cell, height)| (index, cell, (height - y).abs())))
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .filter(|&(_, _, distance)| terrain.is_none_or(|height| distance <= (height - y).abs()))
        .map(|(mesh, cell, _)| (mesh, cell))
}

/// Closed ground below this mean width is the inside of a wall. The waiting
/// rooms of the arenas are closed too, but much wider. Our own limit.
const WALL_WIDTH: f32 = 50.0;

/// Whether `at` is on a narrow part of an object without any line that leads
/// off it, like the top of a wall. No player walks there, and nobody put there
/// gets away.
pub fn sealed(
    mesh: &JmxNvm, objects: &HashMap<u32, Arc<Object>>, cell: Option<usize>, terrain: Option<f32>, at: (f32, f32, f32),
) -> bool {
    let placed = place(mesh, objects, [cell, None], at, (at.0, at.2));
    floor(&placed, terrain, at.1).is_some_and(|(index, cell)| {
        closed(placed[index].nav, cell)
            .is_some_and(|cells| width(placed[index].nav, &cells) < WALL_WIDTH)
    })
}

/// All triangles within reach, if no line leads off the object.
fn closed(nav: &NavMesh, start: u16) -> Option<Vec<u16>> {
    let mut known = vec![start];
    let mut next = 0;
    while let Some(&cell) = known.get(next) {
        next += 1;
        for line in nav.outlines.iter().chain(&*nav.inlines) {
            let first = line.cell_source == cell;
            if !first && line.cell_destination != cell {
                continue;
            }
            let flag = line.collision_flag;
            if flag & INNER == 0 {
                if flag & (0x02 | NOT_THERE) == 0 {
                    return None;
                }
            } else if flag & if first { 0x02 } else { 0x01 } == 0 {
                let other = if first { line.cell_destination } else { line.cell_source };
                if !known.contains(&other) {
                    known.push(other);
                }
            }
        }
    }
    Some(known)
}

/// The mean width of these triangles: twice the area by the length of the border.
fn width(nav: &NavMesh, cells: &[u16]) -> f32 {
    let at = |index: u16| nav.vertices.get(usize::from(index)).map(|vertex| (vertex.0.x, vertex.0.z));
    let area: f32 = cells.iter().filter_map(|&cell| {
        let [a, b, c] = nav.ground.get(usize::from(cell))?.0 .0.map(at);
        let (a, b, c) = (a?, b?, c?);
        Some(((b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1)).abs() / 2.0)
    }).sum();
    let border: f32 = nav.outlines.iter().chain(&*nav.inlines)
        .filter(|line| cells.contains(&line.cell_source) != cells.contains(&line.cell_destination))
        .filter_map(|line| {
            let (a, b) = (at(line.vertex_source)?, at(line.vertex_destination)?);
            Some((b.0 - a.0).hypot(b.1 - a.1))
        }).sum();
    2.0 * area / border.max(f32::EPSILON)
}

fn walk(
    edges: impl Iterator<Item = (u8, (f32, f32), (f32, f32))> + Clone, placed: &[Placed], terrain: Option<f32>,
    from: (f32, f32, f32), to: (f32, f32),
) -> Stride {
    let start = (from.0, from.2);
    let mut on = floor(placed, terrain, from.1);
    let mut after = 0.0;
    // Each round crosses one line. A short step never crosses this many.
    for _ in 0..32 {
        if let Some((index, cell)) = on {
            let mesh = &placed[index];
            let next = mesh.nav.outlines.iter().chain(&*mesh.nav.inlines)
                .filter(|line| line.cell_source == cell || line.cell_destination == cell)
                .filter_map(|line| mesh.crossing(line).map(|(t, _)| (t, line)))
                .filter(|&(t, _)| t > after)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((t, line)) = next else { return Stride::Object(mesh.height(cell).unwrap_or(from.1)) };
            let flag = line.collision_flag;
            on = if flag & INNER == 0 {
                if flag & (0x02 | NOT_THERE) != 0 {
                    return Stride::Blocked;
                }
                None
            } else {
                let first = line.cell_source == cell;
                if flag & if first { 0x02 } else { 0x01 } != 0 {
                    return Stride::Blocked;
                }
                Some((index, if first { line.cell_destination } else { line.cell_source }))
            };
            after = t + STEP;
            continue;
        }
        let walls = edges.clone()
            .filter(|(flag, ..)| flag & 0x03 != 0)
            .filter_map(|(_, a, b)| segments_intersect_2d(start, to, a, b))
            .map(|(_, t)| (t, Meets::Wall));
        let outlines = placed.iter().enumerate().flat_map(|(index, mesh)| {
            mesh.nav.outlines.iter().filter(|line| line.collision_flag & NOT_THERE == 0).filter_map(move |line| {
                let (t, height) = mesh.crossing(line)?;
                ((height - from.1).abs() <= OBJECT_VERTICAL_TOLERANCE).then_some((t, match line.collision_flag & 0x01 {
                    0 => Meets::Enters { mesh: index, cell: line.cell_source },
                    _ => Meets::Wall,
                }))
            })
        });
        match walls.chain(outlines).filter(|&(t, _)| t > after).min_by(|a, b| a.0.total_cmp(&b.0)) {
            None => return Stride::Ground,
            Some((_, Meets::Wall)) => return Stride::Blocked,
            Some((t, Meets::Enters { mesh, cell })) => {
                on = Some((mesh, cell));
                after = t + STEP;
            },
        }
    }
    Stride::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;
    use sr_formats::jmxvbms::{Face, ObjectLines};

    /// A square of 10 by 10 in two triangles at height 12. The outline on the
    /// left has `outer`, the diagonal between the triangles `inner`.
    fn square(outer: u8, inner: u8) -> NavMesh {
        let at = |x, z| (Vector3 { x, y: 12.0, z }, 0);
        let line = |a, b, first, second, flag| ObjectLines {
            vertex_source: a, vertex_destination: b, cell_source: first, cell_destination: second,
            collision_flag: flag, unk: None,
        };
        NavMesh {
            vertices: vec![at(0.0, 0.0), at(10.0, 0.0), at(10.0, 10.0), at(0.0, 10.0)].into(),
            // The first triangle lies on the left, the second on the right.
            ground: vec![(Face([0, 2, 3]), 0, None), (Face([0, 1, 2]), 0, None)].into(),
            outlines: vec![
                line(3, 0, 0, 0xffff, outer), line(0, 1, 1, 0xffff, 8), line(1, 2, 1, 0xffff, 8), line(2, 3, 0, 0xffff, 8),
            ].into(),
            inlines: vec![line(0, 2, 0, 1, inner)].into(),
            event: Box::new([]),
            unk0: 0.0, unk1: 0.0, unk2: 0, unk3: 0,
            unk4: Box::new([]),
        }
    }

    /// The square as the only object of a region. `walls` run across the way.
    fn region(walls: &[(u8, f32)], outer: u8, inner: u8, from: f32, to: f32, y: f32) -> bool {
        ends(walls, outer, inner, from, to, y) == Stride::Blocked
    }

    fn ends(walls: &[(u8, f32)], outer: u8, inner: u8, from: f32, to: f32, y: f32) -> Stride {
        let nav = square(outer, inner);
        let placed = [Placed { nav: &nav, base: 0.0, from: (from, 7.0), to: (to, 7.0) }];
        let edges = walls.iter().map(|&(flag, x)| (flag, (x, 0.0), (x, 100.0)));
        walk(edges, &placed, Some(0.0), (from, y, 7.0), (to, 7.0))
    }

    /// The last floor that the walker stepped on counts, not the nearest one.
    /// Otherwise nobody would get up stairs that begin on the ground.
    #[test]
    fn the_way_ends_on_the_floor_it_led_to() {
        assert_eq!(ends(&[], 8, 4, -6.0, -3.0, 0.0), Stride::Ground);
        assert_eq!(ends(&[], 8, 4, -3.0, 2.0, 0.0), Stride::Object(12.0));
        assert_eq!(ends(&[], 8, 4, 2.0, 9.0, 12.0), Stride::Object(12.0));
        assert_eq!(ends(&[], 8, 4, 9.0, 12.0, 12.0), Stride::Ground);
        assert_eq!(ends(&[], 8, 4, 2.0, 9.0, -60.0), Stride::Ground, "far below the object");
    }

    fn step(outer: u8, inner: u8, from: f32, to: f32, y: f32) -> bool {
        region(&[], outer, inner, from, to, y)
    }

    #[test]
    fn terrain_edges_stop_in_both_directions_whatever_else_they_carry() {
        for (flag, stops) in [(0, false), (1, true), (2, true), (3, true), (4, false), (7, true)] {
            assert_eq!(region(&[(flag, -50.0)], 8, 4, -60.0, -40.0, 0.0), stops, "{flag}");
            assert_eq!(region(&[(flag, -50.0)], 8, 4, -40.0, -60.0, 0.0), stops, "{flag}");
        }
        // Not reached, and below somebody who stands on the object.
        assert!(!region(&[(3, -50.0)], 8, 4, -60.0, -51.0, 0.0));
        assert!(!region(&[(3, 4.0)], 8, 4, 2.0, 5.0, 12.0));
        // The object ends at 10. Behind it the terrain counts again.
        assert!(region(&[(3, 12.0)], 8, 4, 8.0, 14.0, 12.0));
    }

    #[test]
    fn outlines_have_an_outside_and_an_inside() {
        let (out, onto) = ((2.0, -3.0), (-3.0, 2.0));
        for (flag, from_outside, from_inside) in
            [(8, false, false), (8 | 1, true, false), (8 | 2, false, true), (8 | 3, true, true), (8 | 0x10, false, true)]
        {
            assert_eq!(step(flag, 4, onto.0, onto.1, 12.0), from_outside, "{flag:x}");
            assert_eq!(step(flag, 4, out.0, out.1, 12.0), from_inside, "{flag:x}");
        }
        // A bridge does not stop who walks below it.
        assert!(!region(&[], 8 | 3, 4, -3.0, 2.0, -60.0));
    }

    #[test]
    fn an_object_without_a_way_off_is_closed() {
        let mut nav = square(8 | 3, 4);
        assert!(closed(&nav, 0).is_none(), "three sides are open");
        for line in nav.outlines.iter_mut() {
            line.collision_flag = 8 | 3;
        }
        let all = closed(&nav, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(width(&nav, &all), 5.0, "2 * 100 / 40");
        nav.outlines[1].collision_flag = 8;
        assert!(closed(&nav, 0).is_none(), "over the second triangle");
        nav.inlines[0].collision_flag = 4 | 2;
        assert_eq!(closed(&nav, 0), Some(vec![0]));
        assert!(closed(&nav, 1).is_none());
    }

    #[test]
    fn inner_lines_can_stop_one_direction_only() {
        for (flag, forward, back) in [(4, false, false), (4 | 2, true, false), (4 | 1, false, true), (4 | 3, true, true)] {
            assert_eq!(step(8, flag, 5.0, 9.0, 12.0), forward, "{flag}");
            assert_eq!(step(8, flag, 9.0, 5.0, 12.0), back, "{flag}");
        }
    }
}
