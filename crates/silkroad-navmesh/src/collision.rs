//! Joymax NavMesh v2 runtime geometry:
//! - 3D Object NavMesh world-to-local / local-to-world transforms (position + yaw)
//! - Barycentric XZ point-in-triangle & exact Y surface height resolution (fixes sinking on bridges/platforms)
//! - Multi-layer vertical tolerance (50.0 units, distinguishing under-bridge vs on-bridge)
//! - Directional terrain & object edge blocking (preserves one-way portals & passable bridge edges)

use mint::Vector3;
use sr_formats::jmxvbms::{NavMesh, ObjectLines};
use sr_formats::jmxvnvm::{CollisionFlag, JmxNvm, NavCellLink, NavEntry, NavRegionLink};
use std::collections::HashMap;
use std::sync::Arc;

use crate::object::Object;

/// Vertical layer separation tolerance (matching Joymax / AegisCore navmeshv2).
pub const OBJECT_VERTICAL_TOLERANCE: f32 = 50.0;

/// Directional edge bitflags in Joymax `.nvm` / `.bms` NavMesh lines.
pub const EDGE_FLAG_BLOCKED_SRC_TO_DST: u8 = 0x01;
pub const EDGE_FLAG_BLOCKED_DST_TO_SRC: u8 = 0x02;
pub const EDGE_FLAG_BRIDGE: u8 = 0x04;

/// Transform a region-local point `(x, y, z)` into an object's local coordinate frame.
///
/// This is the way back of `dungeon::placed`. With this sign the middle of every outline of the
/// regions around the first towns lies in a cell that names the object, with the other sign 204 of
/// 37058 do not, and buildings stand mirrored.
#[inline]
pub fn world_to_object_local(
    entry_pos: Vector3<f32>,
    entry_yaw: f32,
    x: f32,
    y: f32,
    z: f32,
) -> (f32, f32, f32) {
    let dx = x - entry_pos.x;
    let dy = y - entry_pos.y;
    let dz = z - entry_pos.z;
    let (sin_y, cos_y) = entry_yaw.sin_cos();
    let lx = dx * cos_y + dz * sin_y;
    let lz = dz * cos_y - dx * sin_y;
    (lx, dy, lz)
}

/// Barycentric 2D XZ containment + interpolated Y height on triangle `(a, b, c)`.
pub fn triangle_height_xz(
    a: Vector3<f32>,
    b: Vector3<f32>,
    c: Vector3<f32>,
    px: f32,
    pz: f32,
) -> Option<f32> {
    let v0x = c.x - a.x;
    let v0z = c.z - a.z;
    let v1x = b.x - a.x;
    let v1z = b.z - a.z;
    let v2x = px - a.x;
    let v2z = pz - a.z;

    let denom = v0x * v1z - v1x * v0z;
    if denom.abs() < 1e-6 {
        return None;
    }
    let inv = 1.0 / denom;
    let u = (v2x * v1z - v1x * v2z) * inv;
    let v = (v0x * v2z - v2x * v0z) * inv;

    const EPS: f32 = -1e-4;
    if u >= EPS && v >= EPS && (u + v) <= 1.0 - EPS {
        let w = 1.0 - u - v;
        Some(w * a.y + v * b.y + u * c.y)
    } else {
        None
    }
}

/// 2D line segment intersection `(p1..p2)` vs `(q1..q2)` returning intersection point `(x, z)` and parameter `t in [0,1]`.
pub fn segments_intersect_2d(
    p1: (f32, f32),
    p2: (f32, f32),
    q1: (f32, f32),
    q2: (f32, f32),
) -> Option<((f32, f32), f32)> {
    let rx = p2.0 - p1.0;
    let rz = p2.1 - p1.1;
    let sx = q2.0 - q1.0;
    let sz = q2.1 - q1.1;

    let denom = rx * sz - rz * sx;
    if denom.abs() < 1e-6 {
        return None;
    }
    let qpx = q1.0 - p1.0;
    let qpz = q1.1 - p1.1;
    let t = (qpx * sz - qpz * sx) / denom;
    let u = (qpx * rz - qpz * rx) / denom;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some(((p1.0 + t * rx, p1.1 + t * rz), t))
    } else {
        None
    }
}

/// Evaluate directional edge blocking from `current_cell` across an edge with `(flag, src_cell, dst_cell)`.
#[inline]
pub fn edge_blocks_from_cell(flag: u8, src_cell: u16, dst_cell: u16, current_cell: Option<u16>) -> bool {
    if flag & EDGE_FLAG_BRIDGE != 0 {
        return false;
    }
    if let Some(cur) = current_cell {
        if cur == src_cell {
            return (flag & EDGE_FLAG_BLOCKED_SRC_TO_DST) != 0;
        }
        if cur == dst_cell {
            return (flag & EDGE_FLAG_BLOCKED_DST_TO_SRC) != 0;
        }
    }
    (flag & (EDGE_FLAG_BLOCKED_SRC_TO_DST | EDGE_FLAG_BLOCKED_DST_TO_SRC)) != 0
}

/// Resolve the walkable Y height on an object's `NavMesh` at local `(lx, ly, lz)`.
/// When `reference_y` is provided, picks the surface closest to `reference_y` within `OBJECT_VERTICAL_TOLERANCE`.
/// Otherwise picks the highest walkable surface (ideal for initial spawn / reverse scroll landing).
pub fn object_navmesh_height(
    nav: &NavMesh,
    entry_pos: Vector3<f32>,
    entry_yaw: f32,
    world_x: f32,
    world_z: f32,
    reference_y: Option<f32>,
) -> Option<f32> {
    let ref_y = reference_y.unwrap_or(entry_pos.y);
    let (lx, _ly, lz) = world_to_object_local(entry_pos, entry_yaw, world_x, ref_y, world_z);

    let mut best_y: Option<f32> = None;
    let mut best_dist = f32::INFINITY;

    for (face, _unk, _flag) in nav.ground.iter() {
        let [i0, i1, i2] = face.0;
        let (Some(v0), Some(v1), Some(v2)) = (
            nav.vertices.get(i0 as usize),
            nav.vertices.get(i1 as usize),
            nav.vertices.get(i2 as usize),
        ) else {
            continue;
        };
        if let Some(local_h) = triangle_height_xz(v0.0, v1.0, v2.0, lx, lz) {
            let world_h = entry_pos.y + local_h;
            match reference_y {
                Some(ry) => {
                    let dy = (world_h - ry).abs();
                    if dy <= OBJECT_VERTICAL_TOLERANCE && dy < best_dist {
                        best_dist = dy;
                        best_y = Some(world_h);
                    }
                },
                None => {
                    if best_y.map_or(true, |cur| world_h > cur) {
                        best_y = Some(world_h);
                    }
                },
            }
        }
    }
    best_y
}

/// Check if a 2D movement segment `(from_x, from_z) -> (to_x, to_z)` intersects any blocking edge
/// of a single `NavMesh` object instance at the caller's vertical layer `reference_y`.
pub fn object_navmesh_blocks_segment(
    nav: &NavMesh,
    entry_pos: Vector3<f32>,
    entry_yaw: f32,
    from_xz: (f32, f32),
    to_xz: (f32, f32),
    reference_y: f32,
) -> bool {
    let (fx, fy, fz) = world_to_object_local(entry_pos, entry_yaw, from_xz.0, reference_y, from_xz.1);
    let (tx, _ty, tz) = world_to_object_local(entry_pos, entry_yaw, to_xz.0, reference_y, to_xz.1);

    let check_lines = |lines: &[ObjectLines]| -> bool {
        for line in lines {
            if line.collision_flag & EDGE_FLAG_BRIDGE != 0 {
                continue;
            }
            if (line.collision_flag & (EDGE_FLAG_BLOCKED_SRC_TO_DST | EDGE_FLAG_BLOCKED_DST_TO_SRC)) == 0 {
                continue;
            }
            let (Some(va), Some(vb)) = (
                nav.vertices.get(line.vertex_source as usize),
                nav.vertices.get(line.vertex_destination as usize),
            ) else {
                continue;
            };
            if let Some((_pt, t)) = segments_intersect_2d((fx, fz), (tx, tz), (va.0.x, va.0.z), (vb.0.x, vb.0.z)) {
                let edge_y = va.0.y + (vb.0.y - va.0.y) * t;
                if (fy - edge_y).abs() <= OBJECT_VERTICAL_TOLERANCE {
                    return true;
                }
            }
        }
        false
    };

    check_lines(&nav.outlines) || check_lines(&nav.inlines)
}

/// Resolve walkable height at `(x, z)` considering BOTH terrain heightmap AND 3D NavMesh objects
/// referenced by the tile's `NavCell`.
pub fn resolve_region_height(
    mesh: &JmxNvm,
    objects: &HashMap<u32, Arc<Object>>,
    terrain_height: Option<f32>,
    cell_index: Option<usize>,
    x: f32,
    z: f32,
    reference_y: Option<f32>,
) -> Option<f32> {
    let mut best_object_y: Option<f32> = None;

    let entry_indices: Vec<usize> = match cell_index.and_then(|ci| mesh.nav_cells.get(ci)) {
        Some(cell) if !cell.entries.is_empty() => cell.entries.iter().map(|&idx| idx as usize).collect(),
        _ => (0..mesh.nav_entries.len()).collect(),
    };

    for idx in entry_indices {
        let Some(entry) = mesh.nav_entries.get(idx) else {
            continue;
        };
        if !entry.collision_flag.contains(CollisionFlag::HAS_COLLISION) {
            continue;
        }
        let Some(obj) = objects.get(&entry.id) else {
            continue;
        };
        for nav in obj.nav_meshes() {
            if let Some(h) = object_navmesh_height(nav, entry.position, entry.yaw, x, z, reference_y) {
                best_object_y = match (best_object_y, reference_y) {
                    (Some(cur), Some(ry)) => {
                        if (h - ry).abs() < (cur - ry).abs() { Some(h) } else { Some(cur) }
                    },
                    (Some(cur), None) => Some(cur.max(h)),
                    (None, _) => Some(h),
                };
            }
        }
    }

    match (best_object_y, terrain_height, reference_y) {
        // Standing on an elevated bridge/stone ledge overrides the lower terrain height!
        (Some(obj_y), Some(terr_y), Some(ry)) => {
            if (obj_y - ry).abs() <= (terr_y - ry).abs() || obj_y > terr_y {
                Some(obj_y)
            } else {
                Some(terr_y)
            }
        },
        (Some(obj_y), Some(terr_y), None) => Some(obj_y.max(terr_y)),
        (Some(obj_y), None, _) => Some(obj_y),
        (None, Some(terr_y), _) => Some(terr_y),
        (None, None, _) => None,
    }
}

/// Test whether a region-local segment `(from_x, from_z) -> (to_x, to_z)` hits any blocking terrain
/// cell/region edge or blocking 3D NavMesh object wall.
pub fn region_segment_blocked(
    mesh: &JmxNvm,
    objects: &HashMap<u32, Arc<Object>>,
    from_cell: Option<u16>,
    from_xz: (f32, f32),
    to_xz: (f32, f32),
    reference_y: f32,
) -> bool {
    // 1. Directional terrain internal cell links
    for link in mesh.nav_cell_links.iter() {
        if check_cell_link_blocks(link, from_cell, from_xz, to_xz) {
            return true;
        }
    }
    // 2. Directional terrain border/region links
    for link in mesh.nav_region_links.iter() {
        if check_region_link_blocks(link, from_cell, from_xz, to_xz) {
            return true;
        }
    }
    // 3. 3D Object NavMesh blocking walls (skipping bridge edges and distant vertical layers)
    let candidate_entries: Vec<&NavEntry> = match from_cell.and_then(|c| mesh.nav_cells.get(c as usize)) {
        Some(cell) if !cell.entries.is_empty() => cell
            .entries
            .iter()
            .filter_map(|&idx| mesh.nav_entries.get(idx as usize))
            .collect(),
        _ => mesh.nav_entries.iter().collect(),
    };
    for entry in candidate_entries {
        if !entry.collision_flag.contains(CollisionFlag::HAS_COLLISION) {
            continue;
        }
        let Some(obj) = objects.get(&entry.id) else {
            continue;
        };
        for nav in obj.nav_meshes() {
            if object_navmesh_blocks_segment(nav, entry.position, entry.yaw, from_xz, to_xz, reference_y) {
                return true;
            }
        }
    }
    false
}

fn check_cell_link_blocks(
    link: &NavCellLink,
    from_cell: Option<u16>,
    from_xz: (f32, f32),
    to_xz: (f32, f32),
) -> bool {
    if !edge_blocks_from_cell(link.line_flag, link.cell_source, link.cell_destination, from_cell) {
        return false;
    }
    segments_intersect_2d(from_xz, to_xz, (link.min.x, link.min.y), (link.max.x, link.max.y)).is_some()
}

fn check_region_link_blocks(
    link: &NavRegionLink,
    from_cell: Option<u16>,
    from_xz: (f32, f32),
    to_xz: (f32, f32),
) -> bool {
    if !edge_blocks_from_cell(link.line_flag, link.cell_source, link.cell_destination, from_cell) {
        return false;
    }
    segments_intersect_2d(from_xz, to_xz, (link.min.x, link.min.y), (link.max.x, link.max.y)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sr_formats::jmxvbms::Face;

    fn sample_bridge_navmesh() -> NavMesh {
        // Flat 10x10 square elevated at local Y = 12.0 (simulating a Jangan stone ledge/bridge)
        NavMesh {
            vertices: vec![
                (Vector3 { x: 0.0, y: 12.0, z: 0.0 }, 0),
                (Vector3 { x: 10.0, y: 12.0, z: 0.0 }, 0),
                (Vector3 { x: 10.0, y: 12.0, z: 10.0 }, 0),
                (Vector3 { x: 0.0, y: 12.0, z: 10.0 }, 0),
            ]
            .into_boxed_slice(),
            ground: vec![
                (Face([0, 1, 2]), 0, None),
                (Face([0, 2, 3]), 0, None),
            ]
            .into_boxed_slice(),
            outlines: vec![
                // North edge: solid wall (blocked src->dst)
                ObjectLines {
                    vertex_source: 2,
                    vertex_destination: 3,
                    cell_source: 1,
                    cell_destination: 0xFFFF,
                    collision_flag: EDGE_FLAG_BLOCKED_SRC_TO_DST,
                    unk: None,
                },
                // South edge: bridge transition (passable!)
                ObjectLines {
                    vertex_source: 0,
                    vertex_destination: 1,
                    cell_source: 0,
                    cell_destination: 0xFFFF,
                    collision_flag: EDGE_FLAG_BRIDGE | EDGE_FLAG_BLOCKED_SRC_TO_DST,
                    unk: None,
                },
            ]
            .into_boxed_slice(),
            inlines: Box::new([]),
            event: Box::new([]),
            unk0: 0.0,
            unk1: 0.0,
            unk2: 0,
            unk3: 0,
            unk4: Box::new([]),
        }
    }

    #[test]
    fn elevated_platform_height_overrides_sunken_terrain() {
        let nav = sample_bridge_navmesh();
        let entry_pos = Vector3 { x: 100.0, y: 5.0, z: 200.0 };
        // World height on platform = entry_pos.y (5.0) + local_y (12.0) = 17.0
        let h = object_navmesh_height(&nav, entry_pos, 0.0, 105.0, 205.0, None);
        assert_eq!(h, Some(17.0));
        // Point outside platform returns None
        assert_eq!(object_navmesh_height(&nav, entry_pos, 0.0, 120.0, 205.0, None), None);
    }

    #[test]
    fn vertical_tolerance_separates_under_bridge_and_on_bridge() {
        let nav = sample_bridge_navmesh();
        let entry_pos = Vector3 { x: 0.0, y: 0.0, z: 0.0 };
        // Walking at Y=10.0 is within 50.0 of bridge (Y=12.0) -> snaps to 12.0
        assert_eq!(object_navmesh_height(&nav, entry_pos, 0.0, 5.0, 5.0, Some(10.0)), Some(12.0));
        // Walking far below at Y=-80.0 (> 50.0 away) -> does NOT snap onto high bridge!
        assert_eq!(object_navmesh_height(&nav, entry_pos, 0.0, 5.0, 5.0, Some(-80.0)), None);
    }

    #[test]
    fn directional_edge_blocks_one_way_gate_only_in_blocked_direction() {
        // Blocked src(10) -> dst(20), permitted dst(20) -> src(10)
        assert!(edge_blocks_from_cell(EDGE_FLAG_BLOCKED_SRC_TO_DST, 10, 20, Some(10)));
        assert!(!edge_blocks_from_cell(EDGE_FLAG_BLOCKED_SRC_TO_DST, 10, 20, Some(20)));
        // Bridge flag is always passable
        assert!(!edge_blocks_from_cell(EDGE_FLAG_BRIDGE | EDGE_FLAG_BLOCKED_SRC_TO_DST, 10, 20, Some(10)));
    }

    #[test]
    fn object_wall_blocks_while_bridge_edge_permits_crossing() {
        let nav = sample_bridge_navmesh();
        let entry_pos = Vector3 { x: 0.0, y: 0.0, z: 0.0 };
        // Crossing north solid wall (z=5 -> z=12) at Y=12 is BLOCKED
        assert!(object_navmesh_blocks_segment(&nav, entry_pos, 0.0, (5.0, 5.0), (5.0, 12.0), 12.0));
        // Crossing south bridge edge (z=5 -> z=-2) at Y=12 is PASSABLE
        assert!(!object_navmesh_blocks_segment(&nav, entry_pos, 0.0, (5.0, 5.0), (5.0, -2.0), 12.0));
        // Crossing beneath wall at Y=-100 (> 50 tolerance) is NOT blocked
        assert!(!object_navmesh_blocks_segment(&nav, entry_pos, 0.0, (5.0, 5.0), (5.0, 12.0), -100.0));
    }

    #[test]
    fn a_turned_object_stands_as_the_cave_rooms_do() {
        // The builder places floors with `dungeon::placed`, so this has to be the way back.
        let entry = Vector3 { x: 100.0, y: 5.0, z: 200.0 };
        for yaw in [0.0, 0.7, -2.3, 3.1] {
            let there = crate::dungeon::placed(entry, yaw, Vector3 { x: 30.0, y: 12.0, z: -8.0 });
            let (x, y, z) = world_to_object_local(entry, yaw, there.x, there.y, there.z);
            assert!((x - 30.0).abs() < 1e-3 && (y - 12.0).abs() < 1e-3 && (z + 8.0).abs() < 1e-3, "{yaw}: {x} {y} {z}");
        }
    }
}
