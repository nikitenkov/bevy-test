use std::f32::consts::{FRAC_PI_2, PI};

use super::assets::PlaceholderAssets;
use super::configs::{
    PlaceholderConfigs, WildlifePieceBuilderId, WildlifePresentationProfileConfig,
};
use super::shared::{
    ChildPiecePose, child_piece_spec, ground_contact_piece_spec, posed_child_piece_spec,
    terrain_contact_offset_y,
};
use super::spec::{LandmarkVisualPieceSpec, PlaceholderVisualSpec};
use super::walkers::WalkerVisualMotion;
use crate::prelude::*;

type WildlifePieceSpecBuilder = fn(
    Transform,
    LifeState,
    WalkerVisualMotion,
    &PlaceholderAssets,
    &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec>;

#[allow(clippy::too_many_arguments)]
pub fn visual_spec_with_maturity(
    world_position: Vec2,
    species: WildlifeSpeciesId,
    life_state: LifeState,
    maturity_stage: LivingMaturityStage,
    motion: WalkerVisualMotion,
    wildlife_registry: &WildlifeSpeciesRegistry,
    configs: &PlaceholderConfigs,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    let profile = wildlife_presentation_profile(species, wildlife_registry, configs)?;
    let material = match life_state {
        LifeState::Alive => profile.alive_root_material.handle(assets),
        LifeState::Dead => profile.dead_root_material.handle(assets),
    };
    let mut transform = wildlife_visual_transform(world_position, profile, life_state, motion);
    let maturity_scale = wildlife_maturity_scale(species, maturity_stage, wildlife_registry);
    transform.translation.y *= maturity_scale;
    transform.scale *= maturity_scale;
    let pieces = wildlife_visual_piece_specs(transform, profile, life_state, motion, assets)?;
    Some(PlaceholderVisualSpec {
        root_label: "Body".into(),
        mesh: assets.cuboid_mesh.clone(),
        material,
        transform,
        pieces,
    })
}

pub fn wildlife_visual_transform(
    world_position: Vec2,
    profile: &WildlifePresentationProfileConfig,
    life_state: LifeState,
    motion: WalkerVisualMotion,
) -> Transform {
    let mut transform = Transform::from_translation(Vec3::new(
        world_position.x,
        wildlife_body_height(profile, life_state),
        world_position.y,
    ))
    .with_scale(wildlife_body_scale(profile, life_state));
    transform.rotation = Quat::from_rotation_y(wildlife_root_yaw(motion.root_yaw));
    if life_state == LifeState::Alive {
        transform.translation.y += wildlife_root_bob(profile, motion);
    }
    transform
}

pub fn wildlife_visual_piece_specs(
    parent: Transform,
    profile: &WildlifePresentationProfileConfig,
    life_state: LifeState,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
) -> Option<Vec<LandmarkVisualPieceSpec>> {
    wildlife_piece_spec_builder(&profile.piece_builder)
        .map(|builder| builder(parent, life_state, motion, assets, profile))
}

fn wildlife_maturity_scale(
    species: WildlifeSpeciesId,
    maturity_stage: LivingMaturityStage,
    wildlife_registry: &WildlifeSpeciesRegistry,
) -> f32 {
    match maturity_stage {
        LivingMaturityStage::Juvenile => wildlife_registry
            .reproduction_profile(species)
            .map_or(1.0, |profile| profile.juvenile_scale_multiplier()),
        LivingMaturityStage::Adult => 1.0,
    }
}

fn wildlife_presentation_profile<'a>(
    species: WildlifeSpeciesId,
    wildlife_registry: &WildlifeSpeciesRegistry,
    configs: &'a PlaceholderConfigs,
) -> Option<&'a WildlifePresentationProfileConfig> {
    configs.wildlife_presentation_profile(wildlife_registry.visual_family(species))
}

fn wildlife_body_scale(profile: &WildlifePresentationProfileConfig, life_state: LifeState) -> Vec3 {
    match life_state {
        LifeState::Alive => profile.alive_root_scale,
        LifeState::Dead => profile.dead_root_scale,
    }
}

fn wildlife_body_height(profile: &WildlifePresentationProfileConfig, life_state: LifeState) -> f32 {
    wildlife_body_scale(profile, life_state).y / 2.0
}

const fn wildlife_root_yaw(walker_root_yaw: f32) -> f32 {
    walker_root_yaw - FRAC_PI_2
}

fn wildlife_root_bob(
    profile: &WildlifePresentationProfileConfig,
    motion: WalkerVisualMotion,
) -> f32 {
    profile.bob_amplitude
        * motion.locomotion_blend.clamp(0.0, 1.0)
        * (motion.gait_phase * 2.0).sin()
}

fn gait_signal(motion: WalkerVisualMotion, phase_offset: f32) -> f32 {
    motion.locomotion_blend.clamp(0.0, 1.0) * (motion.gait_phase + phase_offset).sin()
}

const fn locomotion_ground_contact_scale(base: Vec3, motion: WalkerVisualMotion) -> Vec3 {
    let blend = motion.locomotion_blend.clamp(0.0, 1.0);
    Vec3::new(
        0.18f32.mul_add(blend, base.x),
        1.0,
        0.12f32.mul_add(blend, base.z),
    )
}

fn leg_pose(
    offset: Vec3,
    scale: Vec3,
    motion: WalkerVisualMotion,
    phase_offset: f32,
    pitch_amplitude: f32,
    lift_amplitude: f32,
) -> ChildPiecePose {
    let swing = gait_signal(motion, phase_offset);
    ChildPiecePose::new(
        offset + Vec3::new(0.0, swing.max(0.0) * lift_amplitude, 0.0),
        scale,
    )
    .with_pivot(Vec3::new(0.0, scale.y * 0.5, 0.0))
    .with_pitch(pitch_amplitude * swing)
}

pub fn has_wildlife_piece_builder(id: &WildlifePieceBuilderId) -> bool {
    wildlife_piece_spec_builder(id).is_some()
}

fn wildlife_piece_spec_builder(id: &WildlifePieceBuilderId) -> Option<WildlifePieceSpecBuilder> {
    match id.as_ref() {
        "deer" => Some(deer_piece_specs),
        "wolf" => Some(wolf_piece_specs),
        "wild_pig" => Some(wild_pig_piece_specs),
        _ => None,
    }
}

fn deer_piece_specs(
    parent: Transform,
    life_state: LifeState,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    match life_state {
        LifeState::Alive => alive_deer_piece_specs(parent, motion, assets, profile),
        LifeState::Dead => dead_deer_piece_specs(parent, assets, profile),
    }
}

fn wild_pig_piece_specs(
    parent: Transform,
    life_state: LifeState,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    match life_state {
        LifeState::Alive => alive_wild_pig_piece_specs(parent, motion, assets, profile),
        LifeState::Dead => dead_wild_pig_piece_specs(parent, assets, profile),
    }
}

fn wolf_piece_specs(
    parent: Transform,
    life_state: LifeState,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    match life_state {
        LifeState::Alive => alive_wolf_piece_specs(parent, motion, assets, profile),
        LifeState::Dead => dead_wolf_piece_specs(parent, assets, profile),
    }
}

fn alive_deer_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let body = profile.alive_root_material.handle(assets);
    let detail = profile.detail_material.handle(assets);
    let accent = profile.accent_material.handle(assets);
    let contact_y = terrain_contact_offset_y(parent, 0.02);
    let front_pair_phase = 0.0;
    let opposite_pair_phase = PI;

    let mut pieces = vec![ground_contact_piece_spec(
        "GroundContact",
        parent,
        assets,
        Vec3::new(0.0, contact_y, 0.0),
        locomotion_ground_contact_scale(profile.alive_ground_contact_scale, motion),
    )];
    pieces.extend(deer_head_piece_specs(
        parent,
        motion,
        assets,
        body.clone(),
        detail,
    ));
    pieces.extend(deer_leg_piece_specs(
        parent,
        motion,
        assets,
        body,
        front_pair_phase,
        opposite_pair_phase,
    ));
    pieces.extend(deer_detail_piece_specs(parent, motion, assets, accent));
    pieces
}

fn alive_wild_pig_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let body = profile.alive_root_material.handle(assets);
    let detail = profile.detail_material.handle(assets);
    let accent = profile.accent_material.handle(assets);
    let contact_y = terrain_contact_offset_y(parent, 0.02);
    let front_pair_phase = 0.0;
    let opposite_pair_phase = PI;

    let mut pieces = vec![ground_contact_piece_spec(
        "GroundContact",
        parent,
        assets,
        Vec3::new(0.0, contact_y, 0.0),
        locomotion_ground_contact_scale(profile.alive_ground_contact_scale, motion),
    )];
    pieces.extend(pig_head_piece_specs(
        parent,
        motion,
        assets,
        body.clone(),
        detail,
    ));
    pieces.extend(pig_detail_piece_specs(
        parent,
        motion,
        assets,
        accent.clone(),
    ));
    pieces.extend(pig_leg_piece_specs(
        parent,
        motion,
        assets,
        body,
        front_pair_phase,
        opposite_pair_phase,
    ));
    pieces.push(pig_tail_piece_spec(parent, motion, assets, accent));
    pieces
}

fn alive_wolf_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let body = profile.alive_root_material.handle(assets);
    let detail = profile.detail_material.handle(assets);
    let accent = profile.accent_material.handle(assets);
    let contact_y = terrain_contact_offset_y(parent, 0.02);
    let front_pair_phase = 0.0;
    let opposite_pair_phase = PI;

    let mut pieces = vec![ground_contact_piece_spec(
        "GroundContact",
        parent,
        assets,
        Vec3::new(0.0, contact_y, 0.0),
        locomotion_ground_contact_scale(profile.alive_ground_contact_scale, motion),
    )];
    pieces.extend(wolf_head_piece_specs(
        parent,
        motion,
        assets,
        body.clone(),
        detail,
    ));
    pieces.extend(wolf_detail_piece_specs(
        parent,
        motion,
        assets,
        accent.clone(),
    ));
    pieces.extend(wolf_leg_piece_specs(
        parent,
        motion,
        assets,
        body,
        front_pair_phase,
        opposite_pair_phase,
    ));
    pieces
}

fn deer_head_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    body_material: Handle<StandardMaterial>,
    detail_material: Handle<StandardMaterial>,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "Neck",
            assets.cuboid_mesh.clone(),
            body_material,
            parent,
            ChildPiecePose::new(Vec3::new(0.28, 0.12, 0.0), Vec3::new(0.18, 0.24, 0.14))
                .with_pivot(Vec3::new(-0.06, -0.10, 0.0))
                .with_pitch(0.10 * gait_signal(motion, PI)),
        ),
        posed_child_piece_spec(
            "Head",
            assets.sphere_mesh.clone(),
            detail_material,
            parent,
            ChildPiecePose::new(Vec3::new(0.46, 0.14, 0.0), Vec3::splat(0.20))
                .with_pivot(Vec3::new(-0.05, 0.0, 0.0))
                .with_pitch(0.14 * gait_signal(motion, PI * 0.5)),
        ),
    ]
}

fn deer_leg_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    body_material: Handle<StandardMaterial>,
    front_pair_phase: f32,
    opposite_pair_phase: f32,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "LeftFrontLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(0.22, -0.20, 0.09),
                Vec3::new(0.08, 0.26, 0.08),
                motion,
                front_pair_phase,
                0.42,
                0.03,
            ),
        ),
        posed_child_piece_spec(
            "RightFrontLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(0.22, -0.20, -0.09),
                Vec3::new(0.08, 0.26, 0.08),
                motion,
                opposite_pair_phase,
                0.42,
                0.03,
            ),
        ),
        posed_child_piece_spec(
            "LeftRearLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(-0.22, -0.20, 0.09),
                Vec3::new(0.08, 0.26, 0.08),
                motion,
                opposite_pair_phase,
                -0.36,
                0.02,
            ),
        ),
        posed_child_piece_spec(
            "RightRearLeg",
            assets.cuboid_mesh.clone(),
            body_material,
            parent,
            leg_pose(
                Vec3::new(-0.22, -0.20, -0.09),
                Vec3::new(0.08, 0.26, 0.08),
                motion,
                front_pair_phase,
                -0.36,
                0.02,
            ),
        ),
    ]
}

fn deer_detail_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    accent_material: Handle<StandardMaterial>,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "Tail",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            ChildPiecePose::new(Vec3::new(-0.44, 0.05, 0.0), Vec3::new(0.10, 0.10, 0.04))
                .with_pivot(Vec3::new(0.05, 0.03, 0.0))
                .with_pitch(-0.20 * gait_signal(motion, PI * 0.5)),
        ),
        child_piece_spec(
            "LeftAntler",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            Vec3::new(0.48, 0.28, 0.08),
            Vec3::new(0.04, 0.18, 0.04),
        ),
        child_piece_spec(
            "RightAntler",
            assets.cuboid_mesh.clone(),
            accent_material,
            parent,
            Vec3::new(0.48, 0.28, -0.08),
            Vec3::new(0.04, 0.18, 0.04),
        ),
    ]
}

fn pig_head_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    body_material: Handle<StandardMaterial>,
    detail_material: Handle<StandardMaterial>,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "Head",
            assets.cuboid_mesh.clone(),
            body_material,
            parent,
            ChildPiecePose::new(Vec3::new(0.34, 0.04, 0.0), Vec3::new(0.24, 0.18, 0.22))
                .with_pivot(Vec3::new(-0.08, 0.02, 0.0))
                .with_pitch(0.12 * gait_signal(motion, PI * 0.5)),
        ),
        posed_child_piece_spec(
            "Snout",
            assets.cuboid_mesh.clone(),
            detail_material,
            parent,
            ChildPiecePose::new(Vec3::new(0.52, 0.02, 0.0), Vec3::new(0.12, 0.12, 0.12))
                .with_pivot(Vec3::new(-0.04, 0.0, 0.0))
                .with_pitch(0.18 * gait_signal(motion, PI * 0.5)),
        ),
    ]
}

fn wolf_head_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    body_material: Handle<StandardMaterial>,
    detail_material: Handle<StandardMaterial>,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "Neck",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            ChildPiecePose::new(Vec3::new(0.24, 0.10, 0.0), Vec3::new(0.20, 0.20, 0.12))
                .with_pivot(Vec3::new(-0.06, -0.08, 0.0))
                .with_pitch(0.08 * gait_signal(motion, PI)),
        ),
        posed_child_piece_spec(
            "Head",
            assets.cuboid_mesh.clone(),
            body_material,
            parent,
            ChildPiecePose::new(Vec3::new(0.44, 0.12, 0.0), Vec3::new(0.22, 0.16, 0.14))
                .with_pivot(Vec3::new(-0.05, 0.0, 0.0))
                .with_pitch(0.12 * gait_signal(motion, PI * 0.5)),
        ),
        posed_child_piece_spec(
            "Snout",
            assets.cuboid_mesh.clone(),
            detail_material,
            parent,
            ChildPiecePose::new(Vec3::new(0.60, 0.08, 0.0), Vec3::new(0.16, 0.10, 0.10))
                .with_pivot(Vec3::new(-0.05, 0.0, 0.0))
                .with_pitch(0.16 * gait_signal(motion, PI * 0.5)),
        ),
    ]
}

fn pig_detail_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    accent_material: Handle<StandardMaterial>,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "LeftEar",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            Vec3::new(0.36, 0.18, 0.12),
            Vec3::new(0.08, 0.08, 0.04),
        ),
        child_piece_spec(
            "RightEar",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            Vec3::new(0.36, 0.18, -0.12),
            Vec3::new(0.08, 0.08, 0.04),
        ),
        posed_child_piece_spec(
            "BackRidge",
            assets.cuboid_mesh.clone(),
            accent_material,
            parent,
            ChildPiecePose::new(Vec3::new(-0.02, 0.18, 0.0), Vec3::new(0.42, 0.06, 0.08))
                .with_pitch(-0.05 * gait_signal(motion, PI)),
        ),
    ]
}

fn wolf_detail_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    accent_material: Handle<StandardMaterial>,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "LeftEar",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            Vec3::new(0.42, 0.22, 0.08),
            Vec3::new(0.05, 0.10, 0.04),
        ),
        child_piece_spec(
            "RightEar",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            Vec3::new(0.42, 0.22, -0.08),
            Vec3::new(0.05, 0.10, 0.04),
        ),
        posed_child_piece_spec(
            "ShoulderRuff",
            assets.cuboid_mesh.clone(),
            accent_material.clone(),
            parent,
            ChildPiecePose::new(Vec3::new(0.02, 0.18, 0.0), Vec3::new(0.22, 0.08, 0.10))
                .with_pitch(-0.04 * gait_signal(motion, PI)),
        ),
        posed_child_piece_spec(
            "Tail",
            assets.cuboid_mesh.clone(),
            accent_material,
            parent,
            ChildPiecePose::new(Vec3::new(-0.42, 0.08, 0.0), Vec3::new(0.16, 0.06, 0.04))
                .with_pivot(Vec3::new(0.07, 0.02, 0.0))
                .with_pitch(-0.28 * gait_signal(motion, PI * 0.5)),
        ),
    ]
}

fn pig_leg_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    body_material: Handle<StandardMaterial>,
    front_pair_phase: f32,
    opposite_pair_phase: f32,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "LeftFrontLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(0.20, -0.18, 0.14),
                Vec3::new(0.10, 0.18, 0.10),
                motion,
                front_pair_phase,
                0.36,
                0.025,
            ),
        ),
        posed_child_piece_spec(
            "RightFrontLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(0.20, -0.18, -0.14),
                Vec3::new(0.10, 0.18, 0.10),
                motion,
                opposite_pair_phase,
                0.36,
                0.025,
            ),
        ),
        posed_child_piece_spec(
            "LeftRearLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(-0.18, -0.18, 0.14),
                Vec3::new(0.10, 0.18, 0.10),
                motion,
                opposite_pair_phase,
                -0.30,
                0.018,
            ),
        ),
        posed_child_piece_spec(
            "RightRearLeg",
            assets.cuboid_mesh.clone(),
            body_material,
            parent,
            leg_pose(
                Vec3::new(-0.18, -0.18, -0.14),
                Vec3::new(0.10, 0.18, 0.10),
                motion,
                front_pair_phase,
                -0.30,
                0.018,
            ),
        ),
    ]
}

fn wolf_leg_piece_specs(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    body_material: Handle<StandardMaterial>,
    front_pair_phase: f32,
    opposite_pair_phase: f32,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        posed_child_piece_spec(
            "LeftFrontLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(0.22, -0.18, 0.08),
                Vec3::new(0.08, 0.24, 0.08),
                motion,
                front_pair_phase,
                0.40,
                0.03,
            ),
        ),
        posed_child_piece_spec(
            "RightFrontLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(0.22, -0.18, -0.08),
                Vec3::new(0.08, 0.24, 0.08),
                motion,
                opposite_pair_phase,
                0.40,
                0.03,
            ),
        ),
        posed_child_piece_spec(
            "LeftRearLeg",
            assets.cuboid_mesh.clone(),
            body_material.clone(),
            parent,
            leg_pose(
                Vec3::new(-0.20, -0.18, 0.08),
                Vec3::new(0.08, 0.24, 0.08),
                motion,
                opposite_pair_phase,
                -0.34,
                0.02,
            ),
        ),
        posed_child_piece_spec(
            "RightRearLeg",
            assets.cuboid_mesh.clone(),
            body_material,
            parent,
            leg_pose(
                Vec3::new(-0.20, -0.18, -0.08),
                Vec3::new(0.08, 0.24, 0.08),
                motion,
                front_pair_phase,
                -0.34,
                0.02,
            ),
        ),
    ]
}

fn pig_tail_piece_spec(
    parent: Transform,
    motion: WalkerVisualMotion,
    assets: &PlaceholderAssets,
    accent_material: Handle<StandardMaterial>,
) -> LandmarkVisualPieceSpec {
    posed_child_piece_spec(
        "Tail",
        assets.cuboid_mesh.clone(),
        accent_material,
        parent,
        ChildPiecePose::new(Vec3::new(-0.38, 0.06, 0.0), Vec3::new(0.10, 0.10, 0.04))
            .with_pivot(Vec3::new(0.05, 0.02, 0.0))
            .with_pitch(-0.24 * gait_signal(motion, PI * 0.5)),
    )
}

fn dead_deer_piece_specs(
    parent: Transform,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let body = profile.dead_root_material.handle(assets);
    let accent = profile.dead_accent_material.handle(assets);

    vec![
        ground_contact_piece_spec(
            "GroundContact",
            parent,
            assets,
            Vec3::new(0.0, terrain_contact_offset_y(parent, 0.02), 0.0),
            profile.dead_ground_contact_scale,
        ),
        child_piece_spec(
            "Head",
            assets.sphere_mesh.clone(),
            body.clone(),
            parent,
            Vec3::new(0.26, 0.08, 0.0),
            Vec3::splat(0.16),
        ),
        child_piece_spec(
            "AntlerFold",
            assets.cuboid_mesh.clone(),
            accent,
            parent,
            Vec3::new(0.14, 0.12, 0.08),
            Vec3::new(0.08, 0.10, 0.04),
        ),
        child_piece_spec(
            "LegFold",
            assets.cuboid_mesh.clone(),
            body,
            parent,
            Vec3::new(-0.12, 0.02, 0.0),
            Vec3::new(0.30, 0.10, 0.16),
        ),
    ]
}

fn dead_wild_pig_piece_specs(
    parent: Transform,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let body = profile.dead_root_material.handle(assets);
    let detail = profile.dead_detail_material.handle(assets);
    let accent = profile.dead_accent_material.handle(assets);

    vec![
        ground_contact_piece_spec(
            "GroundContact",
            parent,
            assets,
            Vec3::new(0.0, terrain_contact_offset_y(parent, 0.02), 0.0),
            profile.dead_ground_contact_scale,
        ),
        child_piece_spec(
            "Snout",
            assets.cuboid_mesh.clone(),
            detail,
            parent,
            Vec3::new(0.26, 0.04, 0.0),
            Vec3::new(0.16, 0.10, 0.12),
        ),
        child_piece_spec(
            "Fold",
            assets.cuboid_mesh.clone(),
            body,
            parent,
            Vec3::new(-0.06, 0.04, 0.0),
            Vec3::new(0.34, 0.10, 0.20),
        ),
        child_piece_spec(
            "Spill",
            assets.disk_mesh.clone(),
            accent,
            parent,
            Vec3::new(-0.20, -0.02, 0.0),
            Vec3::new(0.28, 0.04, 0.22),
        ),
    ]
}

fn dead_wolf_piece_specs(
    parent: Transform,
    assets: &PlaceholderAssets,
    profile: &WildlifePresentationProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let body = profile.dead_root_material.handle(assets);
    let detail = profile.dead_detail_material.handle(assets);
    let accent = profile.dead_accent_material.handle(assets);

    vec![
        ground_contact_piece_spec(
            "GroundContact",
            parent,
            assets,
            Vec3::new(0.0, terrain_contact_offset_y(parent, 0.02), 0.0),
            profile.dead_ground_contact_scale,
        ),
        child_piece_spec(
            "Head",
            assets.cuboid_mesh.clone(),
            detail,
            parent,
            Vec3::new(0.24, 0.08, 0.0),
            Vec3::new(0.18, 0.12, 0.12),
        ),
        child_piece_spec(
            "Fold",
            assets.cuboid_mesh.clone(),
            body,
            parent,
            Vec3::new(-0.06, 0.04, 0.0),
            Vec3::new(0.34, 0.10, 0.16),
        ),
        child_piece_spec(
            "Tail",
            assets.cuboid_mesh.clone(),
            accent,
            parent,
            Vec3::new(-0.26, 0.04, 0.0),
            Vec3::new(0.18, 0.04, 0.04),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::configs::WildlifePresentationProfileConfig;
    use super::super::test_support::placeholder_spec_for_test;
    use super::super::{
        PlaceholderAssets, PlaceholderConfigs, WalkerVisualMotion, WildlifePlaceholderVisualRequest,
    };
    use super::*;
    use crate::prelude::{
        LifeState, LivingMaturityStage, WildlifeSpeciesId, WildlifeSpeciesRegistry,
        wildlife_visual_families,
    };

    fn wildlife_piece<'a>(
        spec: &'a crate::gameplay::presentation::placeholder::PlaceholderVisualSpec,
        label: &str,
    ) -> &'a crate::gameplay::presentation::placeholder::LandmarkVisualPieceSpec {
        spec.pieces
            .iter()
            .find(|piece| piece.label == label)
            .unwrap()
    }

    fn wildlife_profile<'a>(
        world: &'a World,
        visual_family: &str,
    ) -> &'a WildlifePresentationProfileConfig {
        world
            .resource::<PlaceholderConfigs>()
            .wildlife_presentation_profile(visual_family)
            .unwrap()
    }

    #[test]
    fn placeholder_visual_spec_gives_deer_a_tall_species_specific_profile() {
        let (world, spec) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(20.5, 12.5),
            species: WildlifeSpeciesId::from_authored_key("deer"),
            life_state: LifeState::Alive,
            maturity_stage: LivingMaturityStage::Adult,
            motion: WalkerVisualMotion::default(),
        });
        let assets = world.resource::<PlaceholderAssets>();
        let profile = wildlife_profile(&world, wildlife_visual_families::DEER);

        assert_eq!(spec.root_label, "Body");
        assert_eq!(spec.mesh, assets.cuboid_mesh);
        assert_eq!(
            spec.transform,
            wildlife_visual_transform(
                Vec2::new(20.5, 12.5),
                profile,
                LifeState::Alive,
                WalkerVisualMotion::default(),
            )
        );
        assert!(spec.pieces.iter().any(|piece| piece.label == "Neck"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "LeftAntler"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "RightAntler"));
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "LeftFrontLeg")
        );
        assert!(spec.pieces.iter().any(|piece| piece.label == "Tail"));
    }

    #[test]
    fn placeholder_visual_spec_gives_wild_pigs_a_low_broad_profile() {
        let (_world, spec) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(14.5, 22.5),
            species: WildlifeSpeciesId::from_authored_key("wild_pig"),
            life_state: LifeState::Alive,
            maturity_stage: LivingMaturityStage::Adult,
            motion: WalkerVisualMotion::default(),
        });

        assert_eq!(spec.root_label, "Body");
        assert!(spec.transform.scale.z > spec.transform.scale.y);
        assert!(spec.pieces.iter().any(|piece| piece.label == "Snout"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "BackRidge"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "LeftEar"));
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "RightRearLeg")
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_wolves_a_lean_canid_profile() {
        let (_world, spec) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(18.5, 16.5),
            species: WildlifeSpeciesId::from_authored_key("wolf"),
            life_state: LifeState::Alive,
            maturity_stage: LivingMaturityStage::Adult,
            motion: WalkerVisualMotion::default(),
        });

        assert_eq!(spec.root_label, "Body");
        assert!(spec.transform.scale.x > spec.transform.scale.y);
        assert!(spec.pieces.iter().any(|piece| piece.label == "Snout"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "LeftEar"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "RightEar"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "Tail"));
        assert!(!spec.pieces.iter().any(|piece| piece.label == "LeftAntler"));
    }

    #[test]
    fn juvenile_wildlife_visuals_use_reproduction_scale_multiplier() {
        for species in [
            WildlifeSpeciesId::from_authored_key("deer"),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            WildlifeSpeciesId::from_authored_key("wolf"),
        ] {
            let world_position = Vec2::new(20.5, 12.5);
            let motion = WalkerVisualMotion::default();
            let (world, adult) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
                world_position,
                species,
                life_state: LifeState::Alive,
                maturity_stage: LivingMaturityStage::Adult,
                motion,
            });
            let juvenile = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
                world_position,
                species,
                life_state: LifeState::Alive,
                maturity_stage: LivingMaturityStage::Juvenile,
                motion,
            })
            .1;
            let juvenile_scale = world
                .resource::<WildlifeSpeciesRegistry>()
                .reproduction_profile(species)
                .expect("wildlife species should define reproduction")
                .juvenile_scale_multiplier();

            assert_eq!(
                juvenile.transform.scale,
                adult.transform.scale * juvenile_scale
            );
            assert_eq!(
                juvenile.transform.translation.y,
                adult.transform.translation.y * juvenile_scale
            );
            assert!(juvenile.transform.scale.cmplt(adult.transform.scale).all());
        }
    }

    #[test]
    fn placeholder_visual_spec_gives_dead_wildlife_a_collapsed_silhouette() {
        let (_world, spec) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(11.5, 21.5),
            species: WildlifeSpeciesId::from_authored_key("wild_pig"),
            life_state: LifeState::Dead,
            maturity_stage: LivingMaturityStage::Adult,
            motion: WalkerVisualMotion::default(),
        });

        assert_eq!(spec.root_label, "Body");
        assert!(spec.transform.scale.y < spec.transform.scale.x / 3.0);
        assert!(spec.pieces.iter().any(|piece| piece.label == "Fold"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "Spill"));
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "GroundContact")
        );
    }

    #[test]
    fn placeholder_visual_spec_rotates_alive_wildlife_from_walker_motion() {
        let motion = WalkerVisualMotion {
            root_yaw: 0.8,
            locomotion_blend: 1.0,
            gait_phase: std::f32::consts::FRAC_PI_2,
        };
        let (world, spec) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(9.5, 7.5),
            species: WildlifeSpeciesId::from_authored_key("deer"),
            life_state: LifeState::Alive,
            maturity_stage: LivingMaturityStage::Adult,
            motion,
        });
        let profile = wildlife_profile(&world, wildlife_visual_families::DEER);
        let head = wildlife_piece(&spec, "Head").resolved_transform(spec.transform);
        let head_delta = head.translation - spec.transform.translation;
        let expected_forward = Vec2::new(motion.root_yaw.sin(), motion.root_yaw.cos()).normalize();
        let actual_forward = Vec2::new(head_delta.x, head_delta.z).normalize();

        assert!(actual_forward.distance(expected_forward) < 0.0001);
        assert!(spec.transform.translation.y >= profile.alive_root_scale.y / 2.0);
    }

    #[test]
    fn placeholder_visual_spec_only_swings_wildlife_legs_when_locomotion_is_active() {
        let idle = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(13.5, 8.5),
            species: WildlifeSpeciesId::from_authored_key("wild_pig"),
            life_state: LifeState::Alive,
            maturity_stage: LivingMaturityStage::Adult,
            motion: WalkerVisualMotion {
                root_yaw: 0.3,
                locomotion_blend: 0.0,
                gait_phase: std::f32::consts::FRAC_PI_2,
            },
        })
        .1;
        let moving = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
            world_position: Vec2::new(13.5, 8.5),
            species: WildlifeSpeciesId::from_authored_key("wild_pig"),
            life_state: LifeState::Alive,
            maturity_stage: LivingMaturityStage::Adult,
            motion: WalkerVisualMotion {
                root_yaw: 0.3,
                locomotion_blend: 1.0,
                gait_phase: std::f32::consts::FRAC_PI_2,
            },
        })
        .1;
        let idle_left_front = idle
            .pieces
            .iter()
            .find(|piece| piece.label == "LeftFrontLeg")
            .unwrap();
        let idle_right_front = idle
            .pieces
            .iter()
            .find(|piece| piece.label == "RightFrontLeg")
            .unwrap();
        let moving_left_front = moving
            .pieces
            .iter()
            .find(|piece| piece.label == "LeftFrontLeg")
            .unwrap();
        let moving_right_front = moving
            .pieces
            .iter()
            .find(|piece| piece.label == "RightFrontLeg")
            .unwrap();

        assert_eq!(
            idle_left_front.transform.rotation,
            idle_right_front.transform.rotation
        );
        assert_ne!(
            moving_left_front.transform.rotation,
            moving_right_front.transform.rotation
        );
        assert_ne!(
            idle_left_front.transform.rotation,
            moving_left_front.transform.rotation
        );
    }

    #[test]
    fn placeholder_visual_spec_covers_all_species_and_life_states() {
        for (index, (species, life_state)) in [
            (
                WildlifeSpeciesId::from_authored_key("deer"),
                LifeState::Alive,
            ),
            (
                WildlifeSpeciesId::from_authored_key("deer"),
                LifeState::Dead,
            ),
            (
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                LifeState::Alive,
            ),
            (
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                LifeState::Dead,
            ),
            (
                WildlifeSpeciesId::from_authored_key("wolf"),
                LifeState::Alive,
            ),
            (
                WildlifeSpeciesId::from_authored_key("wolf"),
                LifeState::Dead,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let (_world, spec) = placeholder_spec_for_test(WildlifePlaceholderVisualRequest {
                world_position: Vec2::new(2.5 + index as f32, 3.5 + index as f32),
                species,
                life_state,
                maturity_stage: LivingMaturityStage::Adult,
                motion: WalkerVisualMotion::default(),
            });

            assert!(
                spec.transform.scale.cmpgt(Vec3::ZERO).all(),
                "{species:?} {life_state:?} should use a visible root scale"
            );
            assert!(
                !spec.pieces.is_empty(),
                "{species:?} {life_state:?} should emit child pieces"
            );
            assert!(
                spec.pieces
                    .iter()
                    .all(|piece| piece.transform.scale.cmpgt(Vec3::ZERO).all()),
                "{species:?} {life_state:?} should keep each child piece visible"
            );
        }
    }
}
