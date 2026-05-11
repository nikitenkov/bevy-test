use super::super::assets::PlaceholderAssets;
use super::super::configs::{CitizenPoseId, PlaceholderConfigs};
use super::super::shared::{
    ChildPiecePose, child_piece_transform, ground_contact_piece_spec, posed_child_piece_spec,
};
use super::super::spec::LandmarkVisualPieceSpec;
use super::motion::CitizenVisualMotion;
use super::rig::{CitizenRigPose, citizen_rig_pose};
use crate::prelude::*;

pub fn citizen_visual_piece_specs(
    parent: Transform,
    life_state: LifeState,
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Vec<LandmarkVisualPieceSpec> {
    if life_state == LifeState::Alive {
        return alive_citizen_piece_specs(parent, pose_id, motion, assets, configs);
    }

    dead_citizen_piece_specs(parent, assets, configs)
}

fn alive_citizen_piece_specs(
    parent: Transform,
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Vec<LandmarkVisualPieceSpec> {
    let rig = citizen_rig_pose(pose_id, motion, configs);
    citizen_piece_specs(parent, &rig, assets)
}

fn citizen_piece_specs(
    parent: Transform,
    rig: &CitizenRigPose,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let mut pieces = citizen_core_piece_specs(parent, rig, assets);
    push_citizen_accessory_pieces(&mut pieces, parent, rig, assets);
    push_citizen_leg_pieces(&mut pieces, parent, rig, assets);

    pieces
}

fn citizen_core_piece_specs(
    parent: Transform,
    rig: &CitizenRigPose,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let material = assets.citizen_material.clone();
    vec![
        ground_contact_piece_spec(
            "GroundContact",
            parent,
            assets,
            rig.ground_contact_offset,
            rig.ground_contact_scale,
        ),
        posed_child_piece_spec(
            "Head",
            assets.sphere_mesh.clone(),
            material.clone(),
            parent,
            rig.head,
        ),
        posed_child_piece_spec(
            "Shoulders",
            assets.cuboid_mesh.clone(),
            assets.cloth_material.clone(),
            parent,
            rig.shoulders,
        ),
        posed_child_piece_spec(
            "LeftArm",
            assets.cuboid_mesh.clone(),
            material.clone(),
            parent,
            rig.left_arm,
        ),
        posed_child_piece_spec(
            "RightArm",
            assets.cuboid_mesh.clone(),
            material,
            parent,
            rig.right_arm,
        ),
        posed_child_piece_spec(
            "WaistBand",
            assets.cuboid_mesh.clone(),
            assets.cloth_material.clone(),
            parent,
            rig.waist_band,
        ),
    ]
}

fn push_citizen_accessory_pieces(
    pieces: &mut Vec<LandmarkVisualPieceSpec>,
    parent: Transform,
    rig: &CitizenRigPose,
    assets: &PlaceholderAssets,
) {
    push_optional_piece(
        pieces,
        "Satchel",
        assets.cuboid_mesh.clone(),
        assets.starter_stash_material.clone(),
        parent,
        rig.satchel,
    );
    push_optional_piece(
        pieces,
        "SatchelStrap",
        assets.cuboid_mesh.clone(),
        assets.hardware_material.clone(),
        parent,
        rig.satchel_strap,
    );
    push_optional_piece(
        pieces,
        "CarryBundle",
        assets.cuboid_mesh.clone(),
        assets.starter_stash_material.clone(),
        parent,
        rig.carry_bundle,
    );
    push_optional_piece(
        pieces,
        "CarryStrap",
        assets.cuboid_mesh.clone(),
        assets.hardware_material.clone(),
        parent,
        rig.carry_strap,
    );
    push_optional_piece(
        pieces,
        "WorkApron",
        assets.cuboid_mesh.clone(),
        assets.cloth_material.clone(),
        parent,
        rig.work_apron,
    );
    push_optional_piece(
        pieces,
        "ToolBlank",
        assets.cuboid_mesh.clone(),
        assets.hardware_material.clone(),
        parent,
        rig.tool_blank,
    );
}

fn push_citizen_leg_pieces(
    pieces: &mut Vec<LandmarkVisualPieceSpec>,
    parent: Transform,
    rig: &CitizenRigPose,
    assets: &PlaceholderAssets,
) {
    let material = assets.citizen_material.clone();
    pieces.push(posed_child_piece_spec(
        "LeftLeg",
        assets.cuboid_mesh.clone(),
        material.clone(),
        parent,
        rig.left_leg,
    ));
    pieces.push(posed_child_piece_spec(
        "RightLeg",
        assets.cuboid_mesh.clone(),
        material,
        parent,
        rig.right_leg,
    ));
}

fn push_optional_piece(
    pieces: &mut Vec<LandmarkVisualPieceSpec>,
    label: &'static str,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    parent: Transform,
    pose: Option<ChildPiecePose>,
) {
    if let Some(pose) = pose {
        pieces.push(posed_child_piece_spec(label, mesh, material, parent, pose));
    }
}

fn dead_citizen_piece_specs(
    parent: Transform,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Vec<LandmarkVisualPieceSpec> {
    configs
        .citizen
        .dead
        .iter()
        .map(|piece| LandmarkVisualPieceSpec {
            label: piece.label.clone().into(),
            mesh: piece.mesh.handle(assets),
            material: piece.material.handle(assets),
            transform: child_piece_transform(parent, piece.pose.clone().into()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::placeholder_spec_for_test;
    use super::super::super::{
        CitizenPlaceholderVisualRequest, CitizenPoseId, PlaceholderAssets, PlaceholderConfigs,
    };
    use super::super::{
        ActivityMotion, CitizenVisualMotion, LocomotionMotion, citizen_visual_transform,
    };
    use super::*;

    fn citizen_piece<'a>(
        spec: &'a crate::gameplay::presentation::placeholder::PlaceholderVisualSpec,
        label: &str,
    ) -> &'a crate::gameplay::presentation::placeholder::LandmarkVisualPieceSpec {
        spec.pieces
            .iter()
            .find(|piece| piece.label == label)
            .unwrap()
    }

    fn piece_pitch(
        spec: &crate::gameplay::presentation::placeholder::PlaceholderVisualSpec,
        label: &str,
    ) -> f32 {
        let (pitch, _yaw, _roll) = citizen_piece(spec, label)
            .transform
            .rotation
            .to_euler(EulerRot::XYZ);
        pitch
    }

    fn authored_pose_id(value: &str) -> Option<CitizenPoseId> {
        Some(CitizenPoseId::from(value))
    }

    #[test]
    fn placeholder_visual_spec_gives_citizens_a_torso_and_limbs() {
        let (world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(12.5, 11.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("idle"),
            motion: CitizenVisualMotion::default(),
        });
        let assets: &PlaceholderAssets = world.resource();
        let _configs: &PlaceholderConfigs = world.resource();

        assert_eq!(spec.root_label, "Body");
        assert_eq!(spec.mesh, assets.cuboid_mesh);
        assert_eq!(
            spec.transform,
            citizen_visual_transform(Vec2::new(12.5, 11.5))
        );
        assert!(spec.pieces.iter().any(|piece| piece.label == "Head"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "Shoulders"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "LeftArm"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "RightArm"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "WaistBand"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "Satchel"));
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "SatchelStrap")
        );
        assert!(spec.pieces.iter().any(|piece| piece.label == "LeftLeg"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "RightLeg"));
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "GroundContact")
        );
        assert_ne!(
            citizen_piece(&spec, "LeftLeg").transform.rotation,
            Quat::IDENTITY,
            "the shared idle rig should be able to articulate legs around explicit pivots"
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_dead_citizens_a_collapsed_silhouette() {
        let (_world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(6.5, 7.5),
            life_state: LifeState::Dead,
            pose_id: authored_pose_id("idle"),
            motion: CitizenVisualMotion::default(),
        });

        assert_eq!(spec.root_label, "Body");
        assert!(spec.transform.scale.x > spec.transform.scale.y * 2.0);
        assert!(spec.pieces.iter().any(|piece| piece.label == "Shroud"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "Fold"));
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "GroundContact")
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_carrying_citizens_bundle_silhouettes() {
        let (_world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(8.5, 4.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("carrying"),
            motion: CitizenVisualMotion::default(),
        });

        assert!(spec.pieces.iter().any(|piece| piece.label == "CarryBundle"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "CarryStrap"));
        assert_ne!(
            spec.transform,
            citizen_visual_transform(Vec2::new(8.5, 4.5)),
            "carrying citizens should not reuse the idle transform exactly"
        );
        assert_ne!(
            citizen_piece(&spec, "RightArm").transform.rotation,
            Quat::IDENTITY,
            "carrying citizens should articulate an arm around a local pivot"
        );
        assert_ne!(
            citizen_piece(&spec, "CarryBundle").transform.rotation,
            Quat::IDENTITY,
            "carried props should support explicit local rotations"
        );
    }

    #[test]
    fn placeholder_visual_spec_keeps_stationary_carrying_lower_body_planted() {
        let (_world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(8.5, 4.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("carrying"),
            motion: CitizenVisualMotion::for_activity_blends(1.0, 0.0),
        });

        let left_pitch = piece_pitch(&spec, "LeftLeg");
        let right_pitch = piece_pitch(&spec, "RightLeg");

        assert!(
            (left_pitch - right_pitch).abs() < 0.05,
            "stationary carrying citizens should keep the planted lower body close together"
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_working_citizens_tool_and_apron_silhouettes() {
        let (_world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(9.5, 5.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("working"),
            motion: CitizenVisualMotion::default(),
        });

        assert!(spec.pieces.iter().any(|piece| piece.label == "WorkApron"));
        assert!(spec.pieces.iter().any(|piece| piece.label == "ToolBlank"));
        assert_ne!(
            spec.transform,
            citizen_visual_transform(Vec2::new(9.5, 5.5)),
            "working citizens should not reuse the idle transform exactly"
        );
        assert_ne!(
            citizen_piece(&spec, "Head").transform.rotation,
            Quat::IDENTITY,
            "working citizens should be able to tilt the head around a local pivot"
        );
        assert_ne!(
            citizen_piece(&spec, "Shoulders").transform.rotation,
            Quat::IDENTITY,
            "working citizens should be able to bias the shoulder block"
        );
        assert_ne!(
            citizen_piece(&spec, "ToolBlank").transform.rotation,
            Quat::IDENTITY,
            "working props should support explicit pivoted rotation"
        );
    }

    #[test]
    fn placeholder_visual_spec_applies_motion_to_root_and_locomoting_limbs() {
        let (_world, idle_spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(10.5, 6.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("idle"),
            motion: CitizenVisualMotion::default(),
        });
        let (_world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(10.5, 6.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("idle"),
            motion: CitizenVisualMotion {
                locomotion: LocomotionMotion {
                    root_yaw: std::f32::consts::FRAC_PI_2,
                    locomotion_blend: 1.0,
                    gait_phase: std::f32::consts::FRAC_PI_2,
                },
                activity: ActivityMotion::default(),
            },
        });

        assert_ne!(spec.transform.rotation, Quat::IDENTITY);
        assert!(
            spec.transform.translation.y
                > citizen_visual_transform(Vec2::new(10.5, 6.5)).translation.y
        );
        assert_ne!(
            citizen_piece(&spec, "LeftArm").transform.rotation,
            citizen_piece(&spec, "RightArm").transform.rotation
        );
        assert_ne!(
            citizen_piece(&spec, "LeftLeg").transform.rotation,
            citizen_piece(&spec, "RightLeg").transform.rotation
        );
        assert!(spec.transform.scale.x > idle_spec.transform.scale.x);
        assert!(
            citizen_piece(&spec, "GroundContact").transform.scale.x
                > citizen_piece(&idle_spec, "GroundContact").transform.scale.x
        );
        assert!(
            citizen_piece(&spec, "GroundContact").transform.scale.z
                > citizen_piece(&idle_spec, "GroundContact").transform.scale.z
        );
    }

    #[test]
    fn placeholder_visual_spec_uses_work_phase_to_drive_restrained_loop_motion() {
        let (_world, resting_spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(11.5, 6.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("working"),
            motion: CitizenVisualMotion::for_activity_blends(0.0, 1.0),
        });
        let (_world, active_spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
            world_position: Vec2::new(11.5, 6.5),
            life_state: LifeState::Alive,
            pose_id: authored_pose_id("working"),
            motion: CitizenVisualMotion {
                locomotion: LocomotionMotion::default(),
                activity: ActivityMotion {
                    activity_phase: std::f32::consts::FRAC_PI_2,
                    work_blend: 1.0,
                    ..Default::default()
                },
            },
        });

        assert_ne!(
            citizen_piece(&resting_spec, "ToolBlank").transform.rotation,
            citizen_piece(&active_spec, "ToolBlank").transform.rotation
        );
        assert_ne!(
            citizen_piece(&resting_spec, "Head").transform.rotation,
            citizen_piece(&active_spec, "Head").transform.rotation
        );
    }

    #[test]
    fn placeholder_visual_spec_covers_authored_citizen_pose_profiles_with_visible_piece_scales() {
        for (index, (pose_id, motion)) in [
            ("idle", CitizenVisualMotion::default()),
            (
                "carrying",
                CitizenVisualMotion::for_activity_blends(1.0, 0.0),
            ),
            (
                "working",
                CitizenVisualMotion::for_activity_blends(0.0, 1.0),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let (_world, spec) = placeholder_spec_for_test(CitizenPlaceholderVisualRequest {
                world_position: Vec2::new(15.5 + index as f32, 9.5),
                life_state: LifeState::Alive,
                pose_id: authored_pose_id(pose_id),
                motion,
            });

            assert!(
                spec.transform.scale.cmpgt(Vec3::ZERO).all(),
                "{pose_id} should use a visible root scale"
            );
            assert!(
                !spec.pieces.is_empty(),
                "{pose_id} should emit child pieces"
            );
            assert!(
                spec.pieces
                    .iter()
                    .all(|piece| piece.transform.scale.cmpgt(Vec3::ZERO).all()),
                "{pose_id} should keep every child piece visible"
            );
        }
    }
}
