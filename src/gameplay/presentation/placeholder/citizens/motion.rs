use super::super::configs::{CitizenPoseId, CitizenPoseProfileConfig, PlaceholderConfigs};
use crate::prelude::*;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LocomotionMotion {
    pub root_yaw: f32,
    pub locomotion_blend: f32,
    pub gait_phase: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct ActivityMotion {
    pub activity_phase: f32,
    pub carry_blend: f32,
    pub work_blend: f32,
    pub death_blend: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct CitizenVisualMotion {
    pub locomotion: LocomotionMotion,
    pub activity: ActivityMotion,
}

impl CitizenVisualMotion {
    #[cfg(test)]
    pub const fn for_activity_blends(carry_blend: f32, work_blend: f32) -> Self {
        Self {
            locomotion: LocomotionMotion {
                root_yaw: 0.0,
                locomotion_blend: 0.0,
                gait_phase: 0.0,
            },
            activity: ActivityMotion {
                activity_phase: 0.0,
                carry_blend,
                work_blend,
                death_blend: 0.0,
            },
        }
    }

    fn dead_pose_blend(self) -> f32 {
        if self.is_neutral() {
            1.0
        } else {
            self.activity.death_blend.clamp(0.0, 1.0)
        }
    }

    fn is_neutral(self) -> bool {
        self.locomotion.root_yaw.abs() <= f32::EPSILON
            && self.locomotion.locomotion_blend.abs() <= f32::EPSILON
            && self.locomotion.gait_phase.abs() <= f32::EPSILON
            && self.activity.activity_phase.abs() <= f32::EPSILON
            && self.activity.carry_blend.abs() <= f32::EPSILON
            && self.activity.work_blend.abs() <= f32::EPSILON
            && self.activity.death_blend.abs() <= f32::EPSILON
    }
}

pub const fn citizen_visual_transform(world_position: Vec2) -> Transform {
    Transform::from_translation(Vec3::new(world_position.x, 0.40, world_position.y))
        .with_scale(Vec3::new(0.40, 0.64, 0.30))
}

pub fn citizen_visual_transform_for_activity(
    world_position: Vec2,
    motion: CitizenVisualMotion,
    carry_blend: f32,
    work_blend: f32,
) -> Transform {
    let work_loop = work_loop_signal(motion, work_blend);
    let translation_y = 0.010f32.mul_add(
        work_loop.cos() * work_blend,
        0.03f32.mul_add(carry_blend, -(0.03 * work_blend)),
    );
    let scale_x = 0.03f32.mul_add(carry_blend, 0.05 * work_blend);
    let scale_y = 0.02f32.mul_add(carry_blend, -(0.05 * work_blend));
    let scale_z = 0.05f32.mul_add(carry_blend, 0.03 * work_blend);
    let presence_scale = 0.03 * motion.locomotion.locomotion_blend;
    let pitch = 0.10f32.mul_add(
        -work_blend,
        (-0.14f32).mul_add(motion.locomotion.locomotion_blend, -(0.08 * carry_blend)),
    );
    let roll = (-0.08f32).mul_add(carry_blend, 0.03 * work_loop.sin());
    let mut transform = citizen_visual_transform(world_position);
    transform.translation += Vec3::new(
        0.05f32.mul_add(carry_blend, 0.01 * work_blend),
        translation_y,
        0.0,
    );
    transform.scale += Vec3::new(
        presence_scale + scale_x,
        0.02f32.mul_add(motion.locomotion.locomotion_blend, scale_y),
        (presence_scale * 0.5) + scale_z,
    );
    transform.translation.y += locomotion_root_bob(motion, carry_blend, work_blend);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, motion.locomotion.root_yaw, pitch, roll);
    transform
}

pub const fn dead_citizen_visual_transform(world_position: Vec2) -> Transform {
    Transform::from_translation(Vec3::new(world_position.x, 0.11, world_position.y))
        .with_scale(Vec3::new(0.62, 0.18, 0.34))
}

pub fn oriented_dead_citizen_visual_transform(
    world_position: Vec2,
    motion: CitizenVisualMotion,
) -> Transform {
    let settle = motion.dead_pose_blend();
    let settled = dead_citizen_visual_transform(world_position);
    let falling_scale = Vec3::new(0.54, 0.26, 0.30);
    let falling_y = 0.19;
    let mut transform = settled;
    transform.translation.y = falling_y + (settled.translation.y - falling_y) * settle;
    transform.scale = falling_scale.lerp(settled.scale, settle);
    transform.rotation = Quat::from_euler(
        EulerRot::YXZ,
        motion.locomotion.root_yaw,
        -0.10 * (1.0 - settle),
        -0.18 * (1.0 - settle),
    );
    transform
}

// Presentation tests still need a standalone classifier when they construct
// placeholder citizens from intention/activity state without animation state.
#[cfg(test)]
pub fn citizen_pose_id(
    configs: &PlaceholderConfigs,
    current_intention: CurrentIntention,
    current_activity: Option<&ActivityPrimitive>,
    carrying_inventory: bool,
) -> CitizenPoseId {
    let (carry_blend, work_blend) = if carrying_inventory
        || current_activity.is_some_and(|a| {
            a.is_instant::<PickUpFromInventory>()
                || a.is_instant::<PickUpFromWorkstationOutput>()
                || a.is_instant::<DepositToPublicStorage>()
                || a.is_instant::<DepositToConstruction>()
                || a.is_instant::<DepositToWorkstationInput>()
                || a.is_instant::<ConsumeCarriedResource>()
        }) {
        (1.0, 0.0)
    } else if current_activity.is_some_and(|a| {
        matches!(a, ActivityPrimitive::Timed(_))
            || a.is_instant::<HuntTarget>()
            || a.is_instant::<ApplyConstructionWork>()
            || a.is_instant::<PerformRecipeWork>()
            || a.is_instant::<StartUnattendedRecipeProcess>()
            || a.is_instant::<UnloadUnattendedRecipeOutput>()
            || a.is_instant::<PerformPortableRecipeWork>()
    }) || matches!(current_intention, CurrentIntention::ExecuteSettlementJob(_))
    {
        (0.0, 1.0)
    } else {
        (0.0, 0.0)
    };

    dominant_citizen_pose_id(carry_blend, work_blend, configs)
}

fn effective_activity_blends(
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    configs: &PlaceholderConfigs,
) -> (f32, f32) {
    if motion.is_neutral() {
        let profile = pose_id
            .and_then(|requested| configs.citizen_pose_profile(requested.as_ref()))
            .unwrap_or_else(|| configs.citizen_default_pose_profile().1);
        return (
            profile.blend.carry_weight.clamp(0.0, 1.0),
            profile.blend.work_weight.clamp(0.0, 1.0),
        );
    }

    (
        motion.activity.carry_blend.clamp(0.0, 1.0),
        motion.activity.work_blend.clamp(0.0, 1.0),
    )
}

#[derive(Clone, Copy)]
pub struct CitizenPoseSample<'a> {
    pub carry_blend: f32,
    pub work_blend: f32,
    pub dominant_pose: &'a CitizenPoseProfileConfig,
}

pub fn resolve_citizen_pose_sample<'a>(
    pose_id: Option<&CitizenPoseId>,
    motion: CitizenVisualMotion,
    configs: &'a PlaceholderConfigs,
) -> CitizenPoseSample<'a> {
    let (carry_blend, work_blend) = effective_activity_blends(pose_id, motion, configs);
    CitizenPoseSample {
        carry_blend,
        work_blend,
        dominant_pose: dominant_citizen_pose_profile(carry_blend, work_blend, configs),
    }
}

#[cfg(test)]
pub fn dominant_citizen_pose_id(
    carry_blend: f32,
    work_blend: f32,
    configs: &PlaceholderConfigs,
) -> CitizenPoseId {
    let dominant = dominant_citizen_pose_profile(carry_blend, work_blend, configs);
    configs
        .citizen_visual_config()
        .pose_profiles()
        .find_map(|(pose_id, profile)| std::ptr::eq(profile, dominant).then(|| pose_id.clone()))
        .expect("validated placeholder configs should always resolve a dominant citizen pose")
}

fn dominant_citizen_pose_profile(
    carry_blend: f32,
    work_blend: f32,
    configs: &PlaceholderConfigs,
) -> &CitizenPoseProfileConfig {
    let (_, default_pose) = configs.citizen_default_pose_profile();
    let mut best_pose = default_pose;
    let mut best_score = f32::NEG_INFINITY;
    let mut best_priority = i16::MIN;

    for (_, profile) in configs.citizen_visual_config().pose_profiles() {
        let score = profile.blend.sample(carry_blend, work_blend);
        if !std::ptr::eq(profile, default_pose) && score < profile.blend.activation_threshold {
            continue;
        }

        if score > best_score
            || ((score - best_score).abs() <= f32::EPSILON
                && profile.blend.selection_priority > best_priority)
        {
            best_pose = profile;
            best_score = score;
            best_priority = profile.blend.selection_priority;
        }
    }

    best_pose
}

pub fn locomotion_root_bob(motion: CitizenVisualMotion, carry_blend: f32, work_blend: f32) -> f32 {
    let gait_bob = motion.locomotion.gait_phase.sin().abs()
        * 0.04
        * motion.locomotion.locomotion_blend
        * inverse_scaled(work_blend, 0.20);
    let work_bob = 0.006 * work_loop_signal(motion, work_blend).cos() * work_blend;
    0.005f32.mul_add(carry_blend, gait_bob + work_bob)
}

pub fn work_loop_signal(motion: CitizenVisualMotion, work_blend: f32) -> f32 {
    motion.activity.activity_phase * work_blend.max(0.35)
}

pub fn inverse_scaled(weight: f32, scale: f32) -> f32 {
    (-scale).mul_add(weight, 1.0)
}

#[cfg(test)]
mod tests {
    use super::super::super::{PlaceholderConfigs, placeholder_test_world};
    use super::*;
    use crate::gameplay::ai::{ActivityPrimitive, CurrentIntention, DepositToPublicStorage};

    #[test]
    fn citizen_pose_id_prefers_carrying_before_working_contexts() {
        let world = placeholder_test_world(false);
        let configs = world.resource::<PlaceholderConfigs>();

        assert_eq!(
            citizen_pose_id(configs, CurrentIntention::Idle, None, true),
            CitizenPoseId::from("carrying")
        );
        assert_eq!(
            citizen_pose_id(
                configs,
                CurrentIntention::ExecuteSettlementJob(Entity::from_raw_u32(1).unwrap()),
                Some(ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: Entity::from_raw_u32(2).unwrap(),
                    resource: test_id("sticks"),
                    amount: 3,
                }))
                .as_ref(),
                false,
            ),
            CitizenPoseId::from("carrying")
        );
        assert_eq!(
            citizen_pose_id(
                configs,
                CurrentIntention::ExecuteSettlementJob(Entity::from_raw_u32(1).unwrap()),
                Some(ActivityPrimitive::timed(
                    crate::gameplay::ai::ConstructionWork {
                        site: Entity::from_raw_u32(3).unwrap(),
                        amount: 10,
                        duration: crate::gameplay::world::GameTimeDuration::from_fixed_steps(
                            20,
                            &crate::gameplay::world::GameTimeConfig::default(),
                        ),
                    }
                ))
                .as_ref(),
                false,
            ),
            CitizenPoseId::from("working")
        );
    }

    #[test]
    fn oriented_dead_citizen_visual_transform_settles_into_collapsed_pose() {
        let world_position = Vec2::new(7.5, 3.5);
        let settling = oriented_dead_citizen_visual_transform(
            world_position,
            CitizenVisualMotion {
                locomotion: LocomotionMotion {
                    root_yaw: 0.15,
                    ..Default::default()
                },
                activity: ActivityMotion::default(),
            },
        );
        let settled = oriented_dead_citizen_visual_transform(
            world_position,
            CitizenVisualMotion {
                locomotion: LocomotionMotion {
                    root_yaw: 0.15,
                    ..Default::default()
                },
                activity: ActivityMotion {
                    death_blend: 1.0,
                    ..Default::default()
                },
            },
        );

        assert!(settling.translation.y > settled.translation.y);
        assert!(settling.scale.y > settled.scale.y);
    }
}
