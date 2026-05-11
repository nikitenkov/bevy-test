use super::textures::{PlaceholderTextureHandles, placeholder_detail_texture_handle};
use super::*;
use crate::gameplay::presentation::placeholder::configs::{
    PlaceholderConfigs, PlaceholderMaterialAlphaMode, PlaceholderMaterialConfig,
    PlaceholderMaterialId, PlaceholderMaterialLighting,
};

pub type PlaceholderMaterialHandleMap = HashMap<PlaceholderMaterialId, Handle<StandardMaterial>>;

pub fn create_placeholder_stage_material(
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.21, 0.20),
        perceptual_roughness: 0.76,
        metallic: 0.02,
        alpha_mode: AlphaMode::Opaque,
        ..default()
    })
}

pub fn create_placeholder_debug_ghost_material(
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::srgba(0.62, 0.71, 0.82, 0.34),
        perceptual_roughness: 0.88,
        metallic: 0.0,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    })
}

pub fn create_placeholder_material_handles(
    materials: &mut Assets<StandardMaterial>,
    textures: Option<&PlaceholderTextureHandles>,
    configs: &PlaceholderConfigs,
) -> PlaceholderMaterialHandleMap {
    configs
        .material_configs()
        .iter()
        .map(|(id, config)| {
            (
                id.clone(),
                create_placeholder_material_handle(materials, textures, config),
            )
        })
        .collect()
}

fn create_placeholder_material_handle(
    materials: &mut Assets<StandardMaterial>,
    textures: Option<&PlaceholderTextureHandles>,
    config: &PlaceholderMaterialConfig,
) -> Handle<StandardMaterial> {
    let detail_texture = config
        .detail_texture
        .as_ref()
        .and_then(|id| textures.map(|textures| placeholder_detail_texture_handle(textures, id)));
    let mut material = StandardMaterial {
        base_color: Color::srgba(
            config.base_color.x,
            config.base_color.y,
            config.base_color.z,
            config.base_color.w,
        ),
        base_color_texture: detail_texture,
        alpha_mode: alpha_mode(config.alpha_mode),
        ..default()
    };

    match config.lighting {
        PlaceholderMaterialLighting::Lit => {
            material.perceptual_roughness = 0.76;
            material.metallic = 0.02;
        }
        PlaceholderMaterialLighting::Unlit => {
            material.unlit = true;
        }
    }

    materials.add(material)
}

fn alpha_mode(mode: PlaceholderMaterialAlphaMode) -> AlphaMode {
    match mode {
        PlaceholderMaterialAlphaMode::Opaque => AlphaMode::Opaque,
        PlaceholderMaterialAlphaMode::Blend => AlphaMode::Blend,
    }
}
