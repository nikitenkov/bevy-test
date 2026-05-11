use super::super::configs::{
    CitizenPoseId, CitizenPoseProfileConfig, CitizenRigConfig, PlaceholderConfigs,
};
use super::super::shared::ChildPiecePose;
use super::motion::{
    CitizenVisualMotion, inverse_scaled, locomotion_root_bob, resolve_citizen_pose_sample,
    work_loop_signal,
};
use crate::prelude::*;

#[derive(Clone, Copy)]
pub struct CitizenRigPose {
    pub ground_contact_offset: Vec3,
    pub ground_contact_scale: Vec3,
    pub head: ChildPiecePose,
    pub shoulders: ChildPiecePose,
    pub left_arm: ChildPiecePose,
    pub right_arm: ChildPiecePose,
    pub waist_band: ChildPiecePose,
    pub left_leg: ChildPiecePose,
    pub right_leg: ChildPiecePose,
    pub satchel: Option<ChildPiecePose>,
    pub satchel_strap: Option<ChildPiecePose>,
    pub carry_bundle: Option<ChildPiecePose>,
    pub carry_strap: Option<ChildPiecePose>,
    pub work_apron: Option<ChildPiecePose>,
    pub tool_blank: Option<ChildPiecePose>,
}

impl From<CitizenRigConfig> for CitizenRigPose {
    fn from(config: CitizenRigConfig) -> Self {
        Self {
            ground_contact_offset: config.ground_contact_offset,
            ground_contact_scale: config.ground_contact_scale,
            head: config.head.into(),
            shoulders: config.shoulders.into(),
            left_arm: config.left_arm.into(),
            right_arm: config.right_arm.into(),
            waist_band: config.waist_band.into(),
            left_leg: config.left_leg.into(),
            right_leg: config.right_leg.into(),
            satchel: config.satchel.map(Into::into),
            satchel_strap: config.satchel_strap.map(Into::into),
            carry_bundle: config.carry_bundle.map(Into::into),
            carry_strap: config.carry_strap.map(Into::into),
            work_apron: config.work_apron.map(Into::into),
            tool_blank: config.tool_blank.map(Into::into),
        }
    }
}

pub fn citizen_rig_pose(
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    configs: &PlaceholderConfigs,
) -> CitizenRigPose {
    let pose = resolve_citizen_pose_sample(pose_id, motion, configs);
    let (default_pose_id, default_profile) = configs.citizen_default_pose_profile();
    let mut rig: CitizenRigPose = default_profile.rig.clone().into();
    let mut blended_profiles = configs
        .citizen_visual_config()
        .pose_profiles()
        .filter(|(profile_id, _)| profile_id.as_ref() != default_pose_id.as_ref())
        .collect::<Vec<_>>();
    blended_profiles.sort_by_key(|(_, profile)| profile.blend.blend_order);

    for (_, profile) in blended_profiles {
        let weight = profile
            .blend
            .sample(pose.carry_blend, pose.work_blend)
            .clamp(0.0, 1.0);
        if weight <= f32::EPSILON {
            continue;
        }
        rig = rig.lerp(&CitizenRigPose::from(profile.rig.clone()), weight);
    }

    apply_pose_accessories(&mut rig, pose.dominant_pose);
    apply_locomotion_motion(&mut rig, motion, pose.carry_blend, pose.work_blend);
    apply_work_loop_motion(&mut rig, motion, pose.work_blend);
    rig
}

impl CitizenRigPose {
    fn lerp(self, to: &Self, weight: f32) -> Self {
        Self {
            ground_contact_offset: self
                .ground_contact_offset
                .lerp(to.ground_contact_offset, weight),
            ground_contact_scale: self
                .ground_contact_scale
                .lerp(to.ground_contact_scale, weight),
            head: self.head.lerp(to.head, weight),
            shoulders: self.shoulders.lerp(to.shoulders, weight),
            left_arm: self.left_arm.lerp(to.left_arm, weight),
            right_arm: self.right_arm.lerp(to.right_arm, weight),
            waist_band: self.waist_band.lerp(to.waist_band, weight),
            left_leg: self.left_leg.lerp(to.left_leg, weight),
            right_leg: self.right_leg.lerp(to.right_leg, weight),
            satchel: self.satchel,
            satchel_strap: self.satchel_strap,
            carry_bundle: self.carry_bundle,
            carry_strap: self.carry_strap,
            work_apron: self.work_apron,
            tool_blank: self.tool_blank,
        }
    }
}

fn apply_pose_accessories(rig: &mut CitizenRigPose, dominant_pose: &CitizenPoseProfileConfig) {
    let dominant_rig = CitizenRigPose::from(dominant_pose.rig.clone());
    rig.satchel = dominant_rig.satchel;
    rig.satchel_strap = dominant_rig.satchel_strap;
    rig.carry_bundle = dominant_rig.carry_bundle;
    rig.carry_strap = dominant_rig.carry_strap;
    rig.work_apron = dominant_rig.work_apron;
    rig.tool_blank = dominant_rig.tool_blank;
}

fn apply_locomotion_motion(
    rig: &mut CitizenRigPose,
    motion: CitizenVisualMotion,
    carry_blend: f32,
    work_blend: f32,
) {
    let stride = motion.locomotion.gait_phase.sin() * motion.locomotion.locomotion_blend;
    let counter_stride = -stride;
    let bob = locomotion_root_bob(motion, carry_blend, work_blend);
    let shoulder_bob = bob * 0.75;
    let carry_shift = 0.05f32.mul_add(carry_blend, 0.02 * motion.locomotion.locomotion_blend);
    let arm_swing = 0.58 * inverse_scaled(carry_blend, 0.40) * inverse_scaled(work_blend, 0.55);
    let leg_swing = 0.86 * inverse_scaled(carry_blend, 0.15) * inverse_scaled(work_blend, 0.20);
    let loaded_arm_swing = arm_swing * 0.72;
    let shoulder_pitch =
        (-0.08f32).mul_add(motion.locomotion.locomotion_blend, -(0.05 * carry_blend));

    rig.ground_contact_offset.y -= 0.01 * motion.locomotion.locomotion_blend;
    rig.ground_contact_scale.x +=
        0.12f32.mul_add(motion.locomotion.locomotion_blend, 0.08 * carry_blend);
    rig.ground_contact_scale.z +=
        0.10f32.mul_add(motion.locomotion.locomotion_blend, 0.06 * carry_blend);

    rig.head = rig
        .head
        .offset_by(Vec3::new(-carry_shift * 0.3, bob * 0.45, 0.0))
        .rotate_by(Quat::from_rotation_x(counter_stride * 0.12));
    rig.shoulders = rig
        .shoulders
        .offset_by(Vec3::new(
            carry_shift,
            shoulder_bob,
            0.01 * motion.locomotion.locomotion_blend,
        ))
        .rotate_by(Quat::from_rotation_x(shoulder_pitch));
    rig.waist_band =
        rig.waist_band
            .offset_by(Vec3::new(carry_shift * 0.9, shoulder_bob * 0.5, 0.0));
    rig.left_arm = rig
        .left_arm
        .rotate_by(Quat::from_rotation_x(counter_stride * arm_swing));
    rig.right_arm = rig
        .right_arm
        .rotate_by(Quat::from_rotation_x(stride * loaded_arm_swing));
    rig.left_leg = rig
        .left_leg
        .rotate_by(Quat::from_rotation_x(stride * leg_swing))
        .offset_by(Vec3::new(0.0, shoulder_bob * 0.2, 0.0));
    rig.right_leg = rig
        .right_leg
        .rotate_by(Quat::from_rotation_x(counter_stride * leg_swing))
        .offset_by(Vec3::new(0.0, shoulder_bob * 0.2, 0.0));

    rig.satchel = rig.satchel.map(|p| {
        p.offset_by(Vec3::new(0.0, shoulder_bob * 0.4, 0.0))
            .rotate_by(Quat::from_rotation_x(counter_stride * 0.10))
    });
    rig.satchel_strap = rig
        .satchel_strap
        .map(|p| p.rotate_by(Quat::from_rotation_x(counter_stride * 0.05)));
    rig.carry_bundle = rig.carry_bundle.map(|p| {
        p.offset_by(Vec3::new(0.02 * carry_blend, bob * 0.6, 0.0))
            .rotate_by(Quat::from_euler(
                EulerRot::XYZ,
                stride * 0.12 * carry_blend,
                0.0,
                counter_stride * 0.05 * carry_blend,
            ))
    });
    rig.carry_strap = rig.carry_strap.map(|p| {
        p.rotate_by(Quat::from_euler(
            EulerRot::XYZ,
            counter_stride * 0.06 * carry_blend,
            0.0,
            counter_stride * 0.03 * carry_blend,
        ))
    });
}

fn apply_work_loop_motion(rig: &mut CitizenRigPose, motion: CitizenVisualMotion, work_blend: f32) {
    let loop_blend = work_blend * inverse_scaled(motion.locomotion.locomotion_blend, 0.65);
    if loop_blend <= f32::EPSILON {
        return;
    }

    let loop_signal = work_loop_signal(motion, work_blend);
    let swing = loop_signal.sin();
    let rebound = loop_signal.cos();

    rig.ground_contact_offset.y -= 0.01 * loop_blend;
    rig.ground_contact_scale.x += 0.10 * loop_blend;
    rig.ground_contact_scale.z += 0.08 * loop_blend;
    rig.head = rig
        .head
        .offset_by(Vec3::new(0.0, 0.014 * rebound * loop_blend, 0.0))
        .rotate_by(Quat::from_euler(
            EulerRot::XYZ,
            0.12 * swing * loop_blend,
            0.0,
            0.03 * rebound * loop_blend,
        ));
    rig.shoulders = rig
        .shoulders
        .offset_by(Vec3::new(
            0.0,
            0.014 * rebound * loop_blend,
            0.016 * loop_blend,
        ))
        .rotate_by(Quat::from_rotation_x(0.14 * rebound * loop_blend));
    rig.left_arm = rig.left_arm.rotate_by(Quat::from_euler(
        EulerRot::XYZ,
        0.14 * rebound * loop_blend,
        0.0,
        0.12 * rebound * loop_blend,
    ));
    rig.right_arm = rig.right_arm.rotate_by(Quat::from_euler(
        EulerRot::XYZ,
        -0.40 * swing * loop_blend,
        0.0,
        -0.08 * rebound * loop_blend,
    ));
    rig.waist_band = rig
        .waist_band
        .offset_by(Vec3::new(0.0, 0.0, 0.014 * loop_blend))
        .rotate_by(Quat::from_rotation_x(0.06 * rebound * loop_blend));
    rig.left_leg = rig
        .left_leg
        .offset_by(Vec3::new(-0.015 * loop_blend, 0.0, 0.0));
    rig.right_leg = rig
        .right_leg
        .offset_by(Vec3::new(0.015 * loop_blend, 0.0, 0.0));

    rig.work_apron = rig.work_apron.map(|p| {
        p.offset_by(Vec3::new(0.0, 0.014 * swing * loop_blend, 0.0))
            .rotate_by(Quat::from_rotation_x(0.18 * rebound * loop_blend))
    });
    rig.tool_blank = rig.tool_blank.map(|p| {
        p.offset_by(Vec3::new(
            0.0,
            0.03 * rebound * loop_blend,
            0.02 * loop_blend,
        ))
        .rotate_by(Quat::from_euler(
            EulerRot::XYZ,
            -0.50 * swing * loop_blend,
            0.0,
            -0.12 * rebound * loop_blend,
        ))
    });
}

#[cfg(test)]
mod tests {
    use super::super::super::{CitizenPoseId, PlaceholderConfigs, placeholder_test_world};
    use super::super::{CitizenVisualMotion, LocomotionMotion};
    use super::*;

    #[test]
    fn citizen_rig_pose_uses_dominant_pose_accessories() {
        let world = placeholder_test_world(false);
        let configs = world.resource::<PlaceholderConfigs>();
        let carrying_pose = CitizenPoseId::from("carrying");
        let working_pose = CitizenPoseId::from("working");

        let carrying = citizen_rig_pose(
            Some(&carrying_pose),
            CitizenVisualMotion::default(),
            configs,
        );
        let working =
            citizen_rig_pose(Some(&working_pose), CitizenVisualMotion::default(), configs);

        assert!(carrying.carry_bundle.is_some());
        assert!(carrying.carry_strap.is_some());
        assert!(carrying.work_apron.is_none());
        assert!(carrying.tool_blank.is_none());

        assert!(working.carry_bundle.is_none());
        assert!(working.carry_strap.is_none());
        assert!(working.work_apron.is_some());
        assert!(working.tool_blank.is_some());
    }

    #[test]
    fn citizen_rig_pose_applies_locomotion_counter_swing_to_limbs() {
        let world = placeholder_test_world(false);
        let configs = world.resource::<PlaceholderConfigs>();
        let idle_pose = CitizenPoseId::from("idle");
        let idle = citizen_rig_pose(Some(&idle_pose), CitizenVisualMotion::default(), configs);
        let moving = citizen_rig_pose(
            Some(&idle_pose),
            CitizenVisualMotion {
                locomotion: LocomotionMotion {
                    locomotion_blend: 1.0,
                    gait_phase: std::f32::consts::FRAC_PI_2,
                    ..Default::default()
                },
                ..Default::default()
            },
            configs,
        );

        assert_ne!(moving.left_arm.rotation, moving.right_arm.rotation);
        assert_ne!(moving.left_leg.rotation, moving.right_leg.rotation);
        assert!(moving.ground_contact_scale.x > idle.ground_contact_scale.x);
        assert!(moving.ground_contact_scale.z > idle.ground_contact_scale.z);
    }
}
