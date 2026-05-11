mod motion;
mod pieces;
mod rig;

use super::assets::PlaceholderAssets;
use super::configs::{CitizenPoseId, PlaceholderConfigs};
use super::spec::PlaceholderVisualSpec;
use crate::prelude::*;

pub use motion::{
    ActivityMotion, CitizenVisualMotion, LocomotionMotion, citizen_visual_transform_for_activity,
    oriented_dead_citizen_visual_transform,
};
pub use pieces::citizen_visual_piece_specs;

#[cfg(test)]
pub use motion::{citizen_pose_id, dominant_citizen_pose_id};

#[cfg(test)]
pub const fn citizen_visual_transform(world_position: Vec2) -> Transform {
    motion::citizen_visual_transform(world_position)
}

pub fn citizen_root_transform(
    world_position: Vec2,
    life_state: LifeState,
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    configs: &PlaceholderConfigs,
) -> Transform {
    match life_state {
        LifeState::Alive => {
            let pose = motion::resolve_citizen_pose_sample(pose_id, motion, configs);
            citizen_visual_transform_for_activity(
                world_position,
                motion,
                pose.carry_blend,
                pose.work_blend,
            )
        }
        LifeState::Dead => oriented_dead_citizen_visual_transform(world_position, motion),
    }
}

pub fn visual_spec(
    world_position: Vec2,
    life_state: LifeState,
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    let material = if life_state == LifeState::Alive {
        assets.citizen_material.clone()
    } else {
        assets.dead_citizen_material.clone()
    };
    let transform = citizen_root_transform(world_position, life_state, pose_id, motion, configs);
    Some(PlaceholderVisualSpec {
        root_label: "Body".into(),
        mesh: assets.cuboid_mesh.clone(),
        material,
        transform,
        pieces: citizen_visual_piece_specs(transform, life_state, pose_id, motion, assets, configs),
    })
}
