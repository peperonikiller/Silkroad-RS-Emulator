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
//!
//! An outline with bit `08` leads onto the object that the entry links it to
//! (`010D8107`), and nowhere without a link. Who steps off an object onto a
//! closed tile stops as well (`010D82BC`). The client copies the collision flag
//! of an entry (`010ECFCE`) and never reads it, and from outside it does not
//! compare heights with an outline.

use crate::collision::{segments_intersect_2d, triangle_height_xz, world_to_object_local, OBJECT_VERTICAL_TOLERANCE};
use crate::object::Object;
use mint::Vector3;
use sr_formats::jmxvbms::NavMesh;
use sr_formats::jmxvnvm::JmxNvm;
use std::collections::HashMap;
use std::sync::Arc;

const INNER: u8 = 0x04;
const LINKED: u8 = 0x08;
const NOT_THERE: u8 = 0x10;
/// Crossings this close to the last one are the same corner.
const STEP: f32 = 1e-4;

/// One nav mesh in its place, with the way in its own coordinates.
struct Placed<'a> {
    nav: &'a NavMesh,
    /// The entry in the region, and its links: entry, outline there, outline here.
    entry: u16,
    links: &'a [(u8, u8, u8, u8, u8, u8)],
    base: f32,
    from: (f32, f32),
    to: (f32, f32),
}

impl Placed<'_> {
    fn vertex(&self, index: u16) -> Option<Vector3<f32>> {
        self.nav.vertices.get(usize::from(index)).map(|vertex| vertex.0)
    }

    /// The entry and the outline on the other side of this outline.
    fn link(&self, outline: usize) -> Option<(u16, u16)> {
        let link = self.links.iter().find(|link| usize::from(u16::from_le_bytes([link.4, link.5])) == outline)?;
        let entry = u16::from_le_bytes([link.0, link.1]);
        (entry != u16::MAX).then_some((entry, u16::from_le_bytes([link.2, link.3])))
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

    /// Which part of the way leads up to a line.
    fn crossing(&self, line: &sr_formats::jmxvbms::ObjectLines) -> Option<f32> {
        let (a, b) = (self.vertex(line.vertex_source)?, self.vertex(line.vertex_destination)?);
        segments_intersect_2d(self.from, self.to, (a.x, a.z), (b.x, b.z)).map(|(_, t)| t)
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
    let closed = |(x, z): (f32, f32)| {
        let tile = |at: f32| (0.0..1920.0).contains(&at).then_some((at / 20.0) as usize);
        let tile = tile(x).zip(tile(z)).and_then(|(x, z)| mesh.texture_map.get(x + z * 96));
        tile.is_some_and(|tile| tile.2 & 1 != 0)
    };
    walk(edges, &placed, closed, terrain, from, to)
}

/// The objects that these cells name, as the client looks them up.
fn place<'a>(
    mesh: &'a JmxNvm, objects: &'a HashMap<u32, Arc<Object>>, cells: [Option<usize>; 2], from: (f32, f32, f32), to: (f32, f32),
) -> Vec<Placed<'a>> {
    let start = (from.0, from.2);
    let mut entries: Vec<u16> =
        cells.into_iter().flatten().filter_map(|cell| mesh.nav_cells.get(cell)).flat_map(|cell| &*cell.entries).copied().collect();
    let linked: Vec<u16> = entries.iter()
        .filter_map(|&index| mesh.nav_entries.get(usize::from(index)))
        .flat_map(|entry| &*entry.mount_points)
        .map(|link| u16::from_le_bytes([link.0, link.1]))
        .collect();
    entries.extend(linked);
    entries.sort_unstable();
    entries.dedup();
    let mut placed = Vec::new();
    for (index, entry) in entries.iter().filter_map(|&index| Some((index, mesh.nav_entries.get(usize::from(index))?))) {
        let local = |(x, z): (f32, f32)| {
            let (x, _, z) = world_to_object_local(entry.position, entry.yaw, x, from.1, z);
            (x, z)
        };
        let Some(object) = objects.get(&entry.id) else { continue };
        placed.extend(object.nav_meshes().into_iter().map(|nav| Placed {
            nav, entry: index, links: &entry.mount_points, base: entry.position.y, from: local(start), to: local(to),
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
        closed(&placed[index], cell)
            .is_some_and(|cells| width(placed[index].nav, &cells) < WALL_WIDTH)
    })
}

/// All triangles within reach, if no line leads off the object.
fn closed(mesh: &Placed, start: u16) -> Option<Vec<u16>> {
    let nav = mesh.nav;
    let mut known = vec![start];
    let mut next = 0;
    while let Some(&cell) = known.get(next) {
        next += 1;
        for (index, line) in nav.outlines.iter().chain(&*nav.inlines).enumerate() {
            let first = line.cell_source == cell;
            if !first && line.cell_destination != cell {
                continue;
            }
            let flag = line.collision_flag;
            if flag & INNER == 0 {
                if flag & (0x02 | NOT_THERE) == 0 && (flag & LINKED == 0 || mesh.link(index).is_some()) {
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
    edges: impl Iterator<Item = (u8, (f32, f32), (f32, f32))> + Clone, placed: &[Placed], closed: impl Fn((f32, f32)) -> bool,
    terrain: Option<f32>, from: (f32, f32, f32), to: (f32, f32),
) -> Stride {
    let start = (from.0, from.2);
    // Just behind this part of the way.
    let behind = |t: f32| {
        let (x, z) = (to.0 - start.0, to.1 - start.1);
        let push = 0.5 / x.hypot(z).max(f32::EPSILON);
        (start.0 + x * (t + push), start.1 + z * (t + push))
    };
    let mut on = floor(placed, terrain, from.1);
    let mut after = 0.0;
    // Each round crosses one line. A short step never crosses this many.
    for _ in 0..32 {
        if let Some((index, cell)) = on {
            let mesh = &placed[index];
            let next = mesh.nav.outlines.iter().chain(&*mesh.nav.inlines).enumerate()
                .filter(|(_, line)| line.cell_source == cell || line.cell_destination == cell)
                .filter_map(|(number, line)| mesh.crossing(line).map(|t| (t, number, line)))
                .filter(|&(t, ..)| t > after)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((t, number, line)) = next else { return Stride::Object(mesh.height(cell).unwrap_or(from.1)) };
            let flag = line.collision_flag;
            on = if flag & INNER == 0 {
                if flag & (0x02 | NOT_THERE) != 0 {
                    return Stride::Blocked;
                }
                if flag & LINKED != 0 {
                    let there = mesh.link(number).and_then(|(entry, outline)| {
                        let index = placed.iter().position(|other| other.entry == entry)?;
                        Some((index, placed[index].nav.outlines.get(usize::from(outline))?.cell_source))
                    });
                    if there.is_none() {
                        return Stride::Blocked;
                    }
                    there
                } else if closed(behind(t)) {
                    return Stride::Blocked;
                } else {
                    None
                }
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
                Some((mesh.crossing(line)?, match line.collision_flag & 0x01 {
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
                line(3, 0, 0, 0xffff, outer), line(0, 1, 1, 0xffff, 0), line(1, 2, 1, 0xffff, 0), line(2, 3, 0, 0xffff, 0),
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
        let placed = [Placed { nav: &nav, entry: 0, links: &[], base: 0.0, from: (from, 7.0), to: (to, 7.0) }];
        let edges = walls.iter().map(|&(flag, x)| (flag, (x, 0.0), (x, 100.0)));
        walk(edges, &placed, |_| false, Some(0.0), (from, y, 7.0), (to, 7.0))
    }

    /// The last floor that the walker stepped on counts, not the nearest one.
    /// Otherwise nobody would get up stairs that begin on the ground.
    #[test]
    fn the_way_ends_on_the_floor_it_led_to() {
        assert_eq!(ends(&[], 0, 4, -6.0, -3.0, 0.0), Stride::Ground);
        assert_eq!(ends(&[], 0, 4, -3.0, 2.0, 0.0), Stride::Object(12.0));
        assert_eq!(ends(&[], 0, 4, 2.0, 9.0, 12.0), Stride::Object(12.0));
        assert_eq!(ends(&[], 0, 4, 9.0, 12.0, 12.0), Stride::Ground);
        assert_eq!(ends(&[], 0, 4, 2.0, 9.0, -60.0), Stride::Ground, "far below the object");
    }

    fn on(nav: &NavMesh) -> Placed<'_> {
        Placed { nav, entry: 0, links: &[], base: 0.0, from: (0.0, 0.0), to: (0.0, 0.0) }
    }

    /// Two squares side by side. The outline 1 of the right one touches the outline 0 of the left one.
    #[test]
    fn a_linked_outline_leads_onto_the_other_object_and_nowhere_else() {
        let (left, right) = (square(0, 4), square(8, 4));
        let link = |to: u8| [(to, 0, 2, 0, 0, 0)];
        let run = |links: &[(u8, u8, u8, u8, u8, u8)], closed: bool| {
            let placed = [
                Placed { nav: &right, entry: 5, links, base: 0.0, from: (2.0, 7.0), to: (-3.0, 7.0) },
                Placed { nav: &left, entry: 7, links: &[], base: 3.0, from: (12.0, 7.0), to: (7.0, 7.0) },
            ];
            walk(std::iter::empty(), &placed, |_| closed, Some(0.0), (2.0, 12.0, 7.0), (-3.0, 7.0))
        };
        assert_eq!(run(&link(7), true), Stride::Object(15.0), "the tile below does not count");
        assert_eq!(run(&link(9), false), Stride::Blocked, "an unknown object");
        assert_eq!(run(&[(0xff, 0xff, 0, 0, 0, 0)], false), Stride::Blocked);
        assert_eq!(run(&[], false), Stride::Blocked);
        let mut end = on(&right);
        assert!(closed(&end, 0).is_none(), "three plain sides");
        end.links = &[];
        assert_eq!(end.link(0), None);
    }

    #[test]
    fn nobody_steps_off_an_object_onto_a_closed_tile() {
        let nav = square(0, 4);
        let placed = [Placed { nav: &nav, entry: 0, links: &[], base: 0.0, from: (2.0, 7.0), to: (-3.0, 7.0) }];
        let off = |closed: fn((f32, f32)) -> bool| walk(std::iter::empty(), &placed, closed, Some(0.0), (2.0, 12.0, 7.0), (-3.0, 7.0));
        assert_eq!(off(|(x, _)| x < 0.0), Stride::Blocked);
        assert_eq!(off(|(x, _)| x > 0.0), Stride::Ground);
    }

    fn step(outer: u8, inner: u8, from: f32, to: f32, y: f32) -> bool {
        region(&[], outer, inner, from, to, y)
    }

    #[test]
    fn terrain_edges_stop_in_both_directions_whatever_else_they_carry() {
        for (flag, stops) in [(0, false), (1, true), (2, true), (3, true), (4, false), (7, true)] {
            assert_eq!(region(&[(flag, -50.0)], 0, 4, -60.0, -40.0, 0.0), stops, "{flag}");
            assert_eq!(region(&[(flag, -50.0)], 0, 4, -40.0, -60.0, 0.0), stops, "{flag}");
        }
        // Not reached, and below somebody who stands on the object.
        assert!(!region(&[(3, -50.0)], 0, 4, -60.0, -51.0, 0.0));
        assert!(!region(&[(3, 4.0)], 0, 4, 2.0, 5.0, 12.0));
        // The object ends at 10. Behind it the terrain counts again.
        assert!(region(&[(3, 12.0)], 0, 4, 8.0, 14.0, 12.0));
    }

    #[test]
    fn outlines_have_an_outside_and_an_inside() {
        let (out, onto) = ((2.0, -3.0), (-3.0, 2.0));
        for (flag, from_outside, from_inside) in
            [(0, false, false), (1, true, false), (2, false, true), (3, true, true), (0x10, false, true)]
        {
            assert_eq!(step(flag, 4, onto.0, onto.1, 12.0), from_outside, "{flag:x}");
            assert_eq!(step(flag, 4, out.0, out.1, 12.0), from_inside, "{flag:x}");
        }
        // The client does not compare heights. The side of a bridge that people walk below has bit 10.
        assert!(region(&[], 3, 4, -3.0, 2.0, -60.0));
        assert!(!region(&[], 3 | 0x10, 4, -3.0, 2.0, -60.0));
    }

    #[test]
    fn an_object_without_a_way_off_is_closed() {
        let mut nav = square(3, 4);
        assert!(closed(&on(&nav), 0).is_none(), "three sides are open");
        for line in nav.outlines.iter_mut() {
            line.collision_flag = 3;
        }
        let all = closed(&on(&nav), 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(width(&nav, &all), 5.0, "2 * 100 / 40");
        nav.outlines[1].collision_flag = 0;
        assert!(closed(&on(&nav), 0).is_none(), "over the second triangle");
        nav.inlines[0].collision_flag = 4 | 2;
        assert_eq!(closed(&on(&nav), 0), Some(vec![0]));
        assert!(closed(&on(&nav), 1).is_none());
    }

    #[test]
    fn inner_lines_can_stop_one_direction_only() {
        for (flag, forward, back) in [(4, false, false), (4 | 2, true, false), (4 | 1, false, true), (4 | 3, true, true)] {
            assert_eq!(step(0, flag, 5.0, 9.0, 12.0), forward, "{flag}");
            assert_eq!(step(0, flag, 9.0, 5.0, 12.0), back, "{flag}");
        }
    }
}
