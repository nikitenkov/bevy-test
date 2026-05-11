use crate::prelude::*;

pub struct PlaceholderMeshHandles {
    pub plane: Handle<Mesh>,
    pub cuboid: Handle<Mesh>,
    pub sphere: Handle<Mesh>,
    pub cylinder: Handle<Mesh>,
    pub disk: Handle<Mesh>,
}

pub fn create_placeholder_mesh_handles(meshes: &mut Assets<Mesh>) -> PlaceholderMeshHandles {
    PlaceholderMeshHandles {
        plane: meshes.add(Plane3d::default().mesh().size(1.0, 1.0)),
        cuboid: meshes.add(Cuboid::default()),
        sphere: meshes.add(Sphere::default().mesh().uv(24, 16)),
        cylinder: meshes.add(Cylinder::default()),
        disk: meshes.add(Cylinder::new(1.0, 0.08).mesh().resolution(24)),
    }
}
