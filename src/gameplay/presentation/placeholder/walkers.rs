#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct WalkerVisualMotion {
    pub root_yaw: f32,
    pub locomotion_blend: f32,
    pub gait_phase: f32,
}
