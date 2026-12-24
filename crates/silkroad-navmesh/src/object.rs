use crate::object_info::ObjectInfo;
use crate::FileLoader;
use log::debug;
use sr_formats::jmxvbms::JmxBMesh;
use sr_formats::jmxvbsr::JmxRes;
use sr_formats::jmxvcpd::{JmxCompound, JmxCompoundHeader};
use std::borrow::Borrow;
use std::collections::HashMap;
use std::io;
use std::sync::Arc;

pub enum ObjectFile<'a> {
    Compound(&'a str),
    Resource(&'a str),
    Mesh(&'a str),
}

impl ObjectFile<'_> {
    pub fn from(file_name: &str) -> ObjectFile<'_> {
        if file_name.ends_with(".cpd") {
            Ok(ObjectFile::Compound(file_name))
        } else if file_name.ends_with(".bsr") {
            Ok(ObjectFile::Resource(file_name))
        } else if file_name.ends_with(".bms") {
            Ok(ObjectFile::Mesh(file_name))
        } else {
            Err(())
        }
        .expect("Object should end with either of: .cpd, .bsr, or .bms")
    }

    pub fn file_name(&self) -> &str {
        match &self {
            ObjectFile::Compound(name) => name,
            ObjectFile::Resource(name) => name,
            ObjectFile::Mesh(name) => name,
        }
    }
}

pub enum Object {
    Compound {
        header: JmxCompoundHeader,
        collision_resource: Option<JmxRes>,
        resources: Box<[JmxRes]>,
        collision_meshes: Box<[JmxBMesh]>,
    },
    Resource {
        resource: JmxRes,
        collision_mesh: Option<JmxBMesh>,
    },
    Mesh(JmxBMesh),
}

pub(crate) fn load_collision_bms(res: &JmxRes, loader: &dyn FileLoader) -> Option<JmxBMesh> {
    let raw_path = res.bounding_box.collision_mesh.trim();
    if raw_path.is_empty() {
        return None;
    }
    let normalized = raw_path.replace('\\', "/");
    let data = loader.load_file(&normalized).ok()?;
    let (_, mesh) = JmxBMesh::parse(&data).ok()?;
    Some(mesh)
}

impl Object {
    pub fn from(file: &ObjectFile, loader: &dyn FileLoader) -> io::Result<Object> {
        let res = match file {
            ObjectFile::Compound(path) => {
                let data = loader.load_file(path)?;
                let (_, compound) = JmxCompound::parse(&data).expect("Should be able to parse compound data.");
                let collision_resource = compound
                    .collision_resource_path
                    .to_str()
                    .filter(|name| !name.is_empty())
                    .and_then(|path| {
                        let resource_data = loader.load_file(path).ok()?;
                        let (_, resource) = JmxRes::parse(&resource_data).ok()?;
                        Some(resource)
                    });
                let resources = compound
                    .resource_paths
                    .iter()
                    .filter_map(|resource| resource.to_str().filter(|path| !path.is_empty()))
                    .filter_map(|path| {
                        let resource_data = loader.load_file(path).ok()?;
                        let (_, resource) = JmxRes::parse(&resource_data).ok()?;
                        Some(resource)
                    })
                    .collect::<Box<_>>();
                let mut collision_meshes = Vec::new();
                if let Some(col_res) = &collision_resource {
                    if let Some(bms) = load_collision_bms(col_res, loader) {
                        collision_meshes.push(bms);
                    }
                }
                for r in resources.iter() {
                    if let Some(bms) = load_collision_bms(r, loader) {
                        collision_meshes.push(bms);
                    }
                }
                Object::Compound {
                    header: compound.header,
                    collision_resource,
                    resources,
                    collision_meshes: collision_meshes.into_boxed_slice(),
                }
            },
            ObjectFile::Resource(path) => {
                let data = loader.load_file(path)?;
                let (_, resource) = JmxRes::parse(&data).expect("Should be able to parse resource data.");
                let collision_mesh = load_collision_bms(&resource, loader);
                Object::Resource {
                    resource,
                    collision_mesh,
                }
            },
            ObjectFile::Mesh(path) => {
                let data = loader.load_file(path)?;
                let (_, mesh) = JmxBMesh::parse(&data).expect("Should be able to parse mesh data.");
                Object::Mesh(mesh)
            },
        };
        Ok(res)
    }

    pub fn name(&self) -> &str {
        match &self {
            Object::Compound { header, .. } => header.name.borrow(),
            Object::Resource { resource, .. } => resource.header.name.borrow(),
            Object::Mesh(mesh) => mesh.header.name.borrow(),
        }
    }

    /// Return all embedded 3D NavMesh geometries carried by this object (bridges, ledges, stairs, buildings).
    pub fn nav_meshes(&self) -> Vec<&sr_formats::jmxvbms::NavMesh> {
        match self {
            Object::Compound { collision_meshes, .. } => collision_meshes
                .iter()
                .filter_map(|m| m.nav_mesh.as_ref())
                .collect(),
            Object::Resource { collision_mesh, .. } => collision_mesh
                .as_ref()
                .and_then(|m| m.nav_mesh.as_ref())
                .into_iter()
                .collect(),
            Object::Mesh(mesh) => mesh.nav_mesh.as_ref().into_iter().collect(),
        }
    }
}

pub struct ObjectLoader;

const OBJECT_INFO_FILE: &str = "navmesh/object.ifo";

impl ObjectLoader {
    pub fn load_objects(loader: &dyn FileLoader) -> io::Result<HashMap<u32, Arc<Object>>> {
        let object_info = ObjectInfo::from(&loader.load_file(OBJECT_INFO_FILE)?)?;

        let mut objects = HashMap::new();

        for (id, entry) in object_info.into_iter() {
            let object = ObjectFile::from(entry.file_name());
            match Object::from(&object, loader) {
                Ok(res) => objects.insert(id, Arc::new(res)),
                Err(e) => {
                    debug!("Could not load object: {}", e);
                    continue;
                },
            };
        }

        Ok(objects)
    }
}
