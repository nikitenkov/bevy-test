use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;

use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::gameplay::presentation::placeholder::configs::{
    PlaceholderConfigs, PlaceholderDetailTextureConfig, PlaceholderDetailTextureId,
};
use crate::prelude::*;

pub struct PlaceholderTextureHandles {
    by_id: HashMap<PlaceholderDetailTextureId, Handle<Image>>,
}

pub fn create_placeholder_texture_handles(
    images: &mut Assets<Image>,
    configs: &PlaceholderConfigs,
) -> PlaceholderTextureHandles {
    PlaceholderTextureHandles {
        by_id: configs
            .detail_texture_configs()
            .iter()
            .map(|(id, config)| (id.clone(), create_detail_texture(images, config)))
            .collect(),
    }
}

pub fn placeholder_detail_texture_handle(
    textures: &PlaceholderTextureHandles,
    id: &PlaceholderDetailTextureId,
) -> Handle<Image> {
    textures.by_id.get(id).cloned().expect(
        "validated placeholder material palettes should only reference supported detail textures",
    )
}

fn create_detail_texture(
    images: &mut Assets<Image>,
    config: &PlaceholderDetailTextureConfig,
) -> Handle<Image> {
    const DETAIL_TEXTURE_SIZE: usize = 8;
    const DETAIL_TEXTURE_SIZE_U32: u32 = 8;

    let mut texture_data = Vec::with_capacity(DETAIL_TEXTURE_SIZE * DETAIL_TEXTURE_SIZE * 4);
    for row in &config.pixels {
        for pixel in row {
            texture_data.extend_from_slice(&pixel.rgba());
        }
    }

    let mut image = Image::new_fill(
        Extent3d {
            width: DETAIL_TEXTURE_SIZE_U32,
            height: DETAIL_TEXTURE_SIZE_U32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &texture_data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}
