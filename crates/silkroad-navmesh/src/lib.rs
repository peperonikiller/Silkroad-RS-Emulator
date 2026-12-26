use crate::dungeon::{DungeonMesh, Zone};
use crate::navmesh::NavmeshContainer;
use crate::object::Object;
use silkroad_definitions::Region;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::{fs, io};

pub mod builder;
pub mod collision;
pub mod dungeon;
pub mod heightmap;
pub mod map_info_ext;
pub mod navmesh;
pub mod object;
pub mod object_info;
pub mod region;
pub mod stride;

pub trait FileLoader {
    fn load_file(&self, file_path: &str) -> io::Result<Vec<u8>>;
}

#[cfg(feature = "pk2")]
impl<R: std::io::Read + std::io::Seek> FileLoader for pk2_sync::sync::Pk2<R> {
    fn load_file(&self, file_path: &str) -> io::Result<Vec<u8>> {
        self.read(format!("/{}", file_path))
    }
}

impl FileLoader for Path {
    fn load_file(&self, file_path: &str) -> io::Result<Vec<u8>> {
        fs::read(self.join(file_path))
    }
}

fn get_path_for_region(region: Region) -> String {
    format!("navmesh/nv_{:04x}.nvm", region.id())
}

const MAP_INFO_FILE: &str = "navmesh/mapinfo.mfo";

#[derive(Default)]
pub struct GlobalNavmesh {
    loaded_meshes: HashMap<Region, Arc<NavmeshContainer>>,
    loaded_objects: HashMap<u32, Arc<Object>>,
    dungeons: HashMap<Region, DungeonMesh>,
    /// The event zones of outdoor objects, such as cave entrances, in region coordinates.
    field_zones: HashMap<Region, Vec<Zone>>,
}

impl GlobalNavmesh {
    pub fn region_count(&self) -> usize {
        self.loaded_meshes.len()
    }

    pub fn object_count(&self) -> usize {
        self.loaded_objects.len()
    }

    pub fn dungeon_count(&self) -> usize {
        self.dungeons.len()
    }

    pub fn dungeon(&self, region: Region) -> Option<&DungeonMesh> {
        self.dungeons.get(&region)
    }

    pub fn insert_dungeon(&mut self, region: Region, mesh: DungeonMesh) {
        self.dungeons.insert(region, mesh);
    }

    /// Whether the server knows the ground of this region, in the field or in a dungeon.
    pub fn has_region(&self, region: Region) -> bool {
        self.loaded_meshes.contains_key(&region) || self.dungeons.contains_key(&region)
    }

    pub fn zones(&self, region: Region) -> &[Zone] {
        match self.dungeons.get(&region) {
            Some(dungeon) => dungeon.zones(),
            None => self.field_zones.get(&region).map_or(&[], Vec::as_slice),
        }
    }

    pub fn mesh_for(&self, region: Region) -> Option<Arc<NavmeshContainer>> {
        self.loaded_meshes.get(&region).cloned()
    }

    pub fn mesh_ref_for(&self, region: Region) -> Option<&NavmeshContainer> {
        self.loaded_meshes.get(&region).map(|arc| arc.as_ref())
    }

    /// Resolve exact walkable Y height across BOTH terrain heightmap AND 3D NavMesh objects
    /// (bridges, stone platforms, stairs, town walls).
    pub fn resolve_height(
        &self,
        region: Region,
        x: f32,
        z: f32,
        reference_y: Option<f32>,
    ) -> Option<f32> {
        if let Some(dungeon) = self.dungeons.get(&region) {
            return dungeon.height(x, z, reference_y);
        }
        let container = self.loaded_meshes.get(&region)?;
        let terrain_y = container.walkable_height(x, z);
        let cell_idx = container.cell_index_at(x, z);
        collision::resolve_region_height(
            container.raw_mesh(),
            &self.loaded_objects,
            terrain_y,
            cell_idx,
            x,
            z,
            reference_y,
        )
    }

    /// Check whether a movement segment inside `region` is blocked by directional terrain edges
    /// or 3D NavMesh object walls (respecting passable bridge transitions and 50.0 vertical layers).
    pub fn segment_blocked(
        &self,
        region: Region,
        from_xz: (f32, f32),
        to_xz: (f32, f32),
        reference_y: f32,
    ) -> bool {
        if let Some(dungeon) = self.dungeons.get(&region) {
            return dungeon.blocked(from_xz, to_xz, reference_y);
        }
        let Some(container) = self.loaded_meshes.get(&region) else {
            return true;
        };
        let from_cell = container.cell_index_at(from_xz.0, from_xz.1).map(|c| c as u16);
        collision::region_segment_blocked(
            container.raw_mesh(),
            &self.loaded_objects,
            from_cell,
            from_xz,
            to_xz,
            reference_y,
        )
    }

    /// Whether somebody here stands on an object that no player can leave.
    pub fn sealed(&self, region: Region, at: (f32, f32, f32)) -> bool {
        let Some(container) = self.loaded_meshes.get(&region) else { return false };
        let cell = container.cell_index_at(at.0, at.2);
        let terrain = container.heightmap().height_at_position(at.0, at.2);
        stride::sealed(container.raw_mesh(), &self.loaded_objects, cell, terrain, at)
    }

    /// Where a short way over the field takes a player on the client. See
    /// [`stride`].
    pub fn player_stride(&self, region: Region, from: (f32, f32, f32), to: (f32, f32)) -> stride::Stride {
        let Some(container) = self.loaded_meshes.get(&region) else { return stride::Stride::Unknown };
        let cells = [(from.0, from.2), to].map(|(x, z)| container.cell_index_at(x, z));
        let terrain = container.heightmap().height_at_position(from.0, from.2);
        stride::stride(container.raw_mesh(), &self.loaded_objects, cells, terrain, from, to)
    }
}
