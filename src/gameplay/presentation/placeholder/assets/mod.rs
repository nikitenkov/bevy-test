use super::configs::{PlaceholderConfigs, PlaceholderMaterialId};
mod materials;

mod meshes;

mod textures;

use crate::gameplay::world::ExplorationPresentationMode;
use crate::prelude::*;

pub use materials::create_placeholder_stage_material;

#[derive(Resource, Clone)]
pub struct PlaceholderAssets {
    pub plane_mesh: Handle<Mesh>,
    pub cuboid_mesh: Handle<Mesh>,
    pub sphere_mesh: Handle<Mesh>,
    pub cylinder_mesh: Handle<Mesh>,
    pub disk_mesh: Handle<Mesh>,
    pub ground_material: Handle<StandardMaterial>,
    pub landmark_trim_material: Handle<StandardMaterial>,
    pub stash_marker_material: Handle<StandardMaterial>,
    pub ground_blend_material: Handle<StandardMaterial>,
    pub resource_marker_material: Handle<StandardMaterial>,
    pub starter_stash_material: Handle<StandardMaterial>,
    pub forest_material: Handle<StandardMaterial>,
    pub stone_material: Handle<StandardMaterial>,
    pub building_material: Handle<StandardMaterial>,
    pub hardware_material: Handle<StandardMaterial>,
    pub cloth_material: Handle<StandardMaterial>,
    pub ash_material: Handle<StandardMaterial>,
    pub site_material: Handle<StandardMaterial>,
    pub site_blocked_material: Handle<StandardMaterial>,
    pub citizen_material: Handle<StandardMaterial>,
    pub dead_citizen_material: Handle<StandardMaterial>,
    pub food_node_material: Handle<StandardMaterial>,
    pub material_node_material: Handle<StandardMaterial>,
    pub debug_ghost_material: Handle<StandardMaterial>,
    pub ground_contact_material: Handle<StandardMaterial>,
    pub job_open_material: Handle<StandardMaterial>,
    pub job_claimed_material: Handle<StandardMaterial>,
    pub job_problem_material: Handle<StandardMaterial>,
    pub selection_material: Handle<StandardMaterial>,
    pub pick_volume_material: Handle<StandardMaterial>,
    pub preview_valid_material: Handle<StandardMaterial>,
    pub preview_invalid_material: Handle<StandardMaterial>,
    materials_by_id: HashMap<PlaceholderMaterialId, Handle<StandardMaterial>>,
}

impl PlaceholderAssets {
    pub fn material(&self, id: &PlaceholderMaterialId) -> Option<Handle<StandardMaterial>> {
        self.materials_by_id.get(id).cloned()
    }

    pub fn ground_surface_material(
        &self,
        mode: ExplorationPresentationMode,
    ) -> Handle<StandardMaterial> {
        match mode {
            ExplorationPresentationMode::Normal => self.ground_material.clone(),
            ExplorationPresentationMode::DebugFullVision => self.ground_blend_material.clone(),
        }
    }
}

pub fn initialize_placeholder_assets(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut images: Option<ResMut<Assets<Image>>>,
    configs: Option<Res<PlaceholderConfigs>>,
    existing_assets: Option<Res<PlaceholderAssets>>,
) {
    if existing_assets.is_some() {
        return;
    }

    let (Some(mut meshes), Some(mut materials), Some(configs)) = (meshes, materials, configs)
    else {
        return;
    };

    let mesh_handles = meshes::create_placeholder_mesh_handles(&mut meshes);
    let textures = images
        .as_deref_mut()
        .map(|images| textures::create_placeholder_texture_handles(images, &configs));
    let material_handles =
        materials::create_placeholder_material_handles(&mut materials, textures.as_ref(), &configs);
    let ground_material = required_material_handle(&material_handles, "ground");
    let ground_blend_material = {
        let mut material = materials
            .get(&ground_material)
            .cloned()
            .expect("ground material handle should exist");
        material.alpha_mode = AlphaMode::Blend;
        materials.add(material)
    };
    let landmark_trim_material = required_material_handle(&material_handles, "landmark_trim");
    let stash_marker_material = required_material_handle(&material_handles, "stash_marker");
    let resource_marker_material = required_material_handle(&material_handles, "resource_marker");
    let starter_stash_material = required_material_handle(&material_handles, "starter_stash");
    let forest_material = required_material_handle(&material_handles, "forest");
    let stone_material = required_material_handle(&material_handles, "stone");
    let building_material = required_material_handle(&material_handles, "building");
    let hardware_material = required_material_handle(&material_handles, "hardware");
    let cloth_material = required_material_handle(&material_handles, "cloth");
    let ash_material = required_material_handle(&material_handles, "ash");
    let site_material = required_material_handle(&material_handles, "site");
    let site_blocked_material = required_material_handle(&material_handles, "site_blocked");
    let citizen_material = required_material_handle(&material_handles, "citizen");
    let dead_citizen_material = required_material_handle(&material_handles, "dead_citizen");
    let food_node_material = required_material_handle(&material_handles, "food_node");
    let material_node_material = required_material_handle(&material_handles, "material_node");
    let debug_ghost_material = materials::create_placeholder_debug_ghost_material(&mut materials);
    let ground_contact_material = required_material_handle(&material_handles, "ground_contact");
    let job_open_material = required_material_handle(&material_handles, "job_open");
    let job_claimed_material = required_material_handle(&material_handles, "job_claimed");
    let job_problem_material = required_material_handle(&material_handles, "job_problem");
    let selection_material = required_material_handle(&material_handles, "selection");
    let pick_volume_material = required_material_handle(&material_handles, "pick_volume");
    let preview_valid_material = required_material_handle(&material_handles, "preview_valid");
    let preview_invalid_material = required_material_handle(&material_handles, "preview_invalid");
    commands.insert_resource(PlaceholderAssets {
        plane_mesh: mesh_handles.plane,
        cuboid_mesh: mesh_handles.cuboid,
        sphere_mesh: mesh_handles.sphere,
        cylinder_mesh: mesh_handles.cylinder,
        disk_mesh: mesh_handles.disk,
        ground_material,
        ground_blend_material,
        landmark_trim_material,
        stash_marker_material,
        resource_marker_material,
        starter_stash_material,
        forest_material,
        stone_material,
        building_material,
        hardware_material,
        cloth_material,
        ash_material,
        site_material,
        site_blocked_material,
        citizen_material,
        dead_citizen_material,
        food_node_material,
        material_node_material,
        debug_ghost_material,
        ground_contact_material,
        job_open_material,
        job_claimed_material,
        job_problem_material,
        selection_material,
        pick_volume_material,
        preview_valid_material,
        preview_invalid_material,
        materials_by_id: material_handles,
    });
}

fn required_material_handle(
    materials_by_id: &HashMap<PlaceholderMaterialId, Handle<StandardMaterial>>,
    id: &str,
) -> Handle<StandardMaterial> {
    materials_by_id
        .get(&PlaceholderMaterialId::from(id))
        .cloned()
        .expect("validated placeholder configs should define every required runtime material id")
}
