use crate::navmesh::NavmeshContainer;
use crate::object::Object;
use silkroad_definitions::Region;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::{fs, io};

pub mod builder;
pub mod collision;
pub mod heightmap;
pub mod map_info_ext;
pub mod navmesh;
pub mod object;
pub mod object_info;
pub mod region;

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
}

impl GlobalNavmesh {
    pub fn region_count(&self) -> usize {
        self.loaded_meshes.len()
    }

    pub fn object_count(&self) -> usize {
        self.loaded_objects.len()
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
}
