use crate::heightmap::Heightmap;
use crate::Region;
use sr_formats::jmxvnvm::JmxNvm;
use std::fmt::{Debug, Formatter};

const TERRAIN_TILES: usize = 96;
const HEIGHT_VERTICES: usize = TERRAIN_TILES + 1;
const MESH_TILE_SIZE: usize = 20;

pub struct NavmeshContainer {
    region: Region,
    mesh: JmxNvm,
}

impl Debug for NavmeshContainer {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "Navmesh@{}", self.region)
    }
}

impl NavmeshContainer {
    pub fn new(region: Region, jmx: JmxNvm) -> Self {
        Self { region, mesh: jmx }
    }

    pub fn walkable_height(&self, x: f32, z: f32) -> Option<f32> {
        let extent = (TERRAIN_TILES * MESH_TILE_SIZE) as f32;
        if !(0.0..extent).contains(&x) || !(0.0..extent).contains(&z) {
            return None;
        }

        let tile_x = x as usize / MESH_TILE_SIZE;
        let tile_z = z as usize / MESH_TILE_SIZE;
        let (cell_lo, cell_hi, flags, _) = self.mesh.texture_map[tile_x + tile_z * TERRAIN_TILES];
        let cell_index = u32::from(cell_lo) | (u32::from(cell_hi) << 16);
        let cell = self.mesh.nav_cells.get(cell_index as usize)?;
        if flags & 1 != 0 || !(cell.min.x..=cell.max.x).contains(&x) || !(cell.min.y..=cell.max.y).contains(&z) {
            return None;
        }

        self.heightmap().height_at_position(x, z)
    }

    pub fn cell_index_at(&self, x: f32, z: f32) -> Option<usize> {
        let extent = (TERRAIN_TILES * MESH_TILE_SIZE) as f32;
        if !(0.0..extent).contains(&x) || !(0.0..extent).contains(&z) {
            return None;
        }
        let tile_x = x as usize / MESH_TILE_SIZE;
        let tile_z = z as usize / MESH_TILE_SIZE;
        let (cell_lo, cell_hi, _, _) = self.mesh.texture_map[tile_x + tile_z * TERRAIN_TILES];
        let cell_index = (u32::from(cell_lo) | (u32::from(cell_hi) << 16)) as usize;
        if cell_index < self.mesh.nav_cells.len() {
            Some(cell_index)
        } else {
            None
        }
    }

    pub fn raw_mesh(&self) -> &JmxNvm {
        &self.mesh
    }

    pub fn heightmap(&self) -> Heightmap<'_> {
        Heightmap::new(&self.mesh.height_map, HEIGHT_VERTICES, MESH_TILE_SIZE)
    }
}
