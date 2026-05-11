use std::f32::consts::TAU;

pub fn smooth_towards(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    if dt <= f32::EPSILON {
        return target;
    }

    advance_angle(current, target, rate * dt)
}

pub fn blend_towards(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    if dt <= f32::EPSILON {
        return target;
    }

    approach_scalar(current, target, rate * dt)
}

pub fn advance_phase(phase: f32, speed: f32, dt: f32) -> f32 {
    (phase + speed * dt).rem_euclid(TAU)
}

pub fn wrap_angle(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI
}

pub fn advance_angle(current: f32, target: f32, max_step: f32) -> f32 {
    let delta = wrap_angle(target - current);
    if delta.abs() <= max_step {
        target
    } else {
        wrap_angle(delta.signum().mul_add(max_step, current))
    }
}

fn approach_scalar(current: f32, target: f32, max_step: f32) -> f32 {
    let delta = target - current;
    if delta.abs() <= max_step {
        target
    } else {
        delta.signum().mul_add(max_step, current)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;
    use std::f32::consts::PI;
    use std::f32::consts::TAU;

    use super::*;

    #[test]
    fn smooth_towards_returns_target_when_dt_is_zero() {
        assert_eq!(smooth_towards(0.5, 1.0, 5.0, 0.0), 1.0);
    }

    #[test]
    fn smooth_towards_advances_toward_target() {
        let result = smooth_towards(0.0, 1.0, 5.0, 0.1);
        assert!(result > 0.0);
        assert!(result < 1.0);
    }

    #[test]
    fn smooth_towards_reaches_target_when_rate_is_high() {
        assert_eq!(smooth_towards(0.0, 1.0, 1000.0, 0.1), 1.0);
    }

    #[test]
    fn smooth_towards_wraps_angles_across_pi_boundary() {
        let result = smooth_towards(-PI, PI, 1000.0, 0.1);
        assert!((result - PI).abs() < 0.01);
    }

    #[test]
    fn smooth_towards_takes_shortest_path_around_circle() {
        let result = smooth_towards(FRAC_PI_2, -FRAC_PI_2, 1000.0, 0.1);
        assert!(result < 0.0);
        assert!(result > -PI);
    }

    #[test]
    fn blend_towards_returns_target_when_dt_is_zero() {
        assert_eq!(blend_towards(0.3, 0.8, 5.0, 0.0), 0.8);
    }

    #[test]
    fn blend_towards_advances_toward_target() {
        let result = blend_towards(0.0, 1.0, 10.0, 0.1);
        assert!(result > 0.0);
        assert!(result <= 1.0);
    }

    #[test]
    fn blend_towards_reaches_target_when_rate_is_high() {
        assert_eq!(blend_towards(0.0, 1.0, 1000.0, 0.1), 1.0);
    }

    #[test]
    fn blend_towards_clamps_overshoot() {
        let result = blend_towards(0.9, 0.0, 10.0, 0.1);
        assert!(result >= 0.0);
        assert!(result <= 0.9);
    }

    #[test]
    fn blend_towards_stays_at_target_when_very_close() {
        let result = blend_towards(0.999, 1.0, 10.0, 0.001);
        assert!((result - 1.0).abs() < 0.001);
    }

    #[test]
    fn advance_phase_wraps_at_taau() {
        let result = advance_phase(TAU - 0.1, 1.0, 0.2);
        assert!(result < 0.2);
    }

    #[test]
    fn advance_phase_returns_same_when_dt_is_zero() {
        let phase = 1.5;
        assert_eq!(advance_phase(phase, 10.0, 0.0), phase);
    }

    #[test]
    fn advance_phase_advances_by_speed_times_dt() {
        let result = advance_phase(0.0, 10.0, 0.5);
        assert!((result - 5.0).abs() < f32::EPSILON);
    }

    #[test]
    fn advance_phase_wraps_correctly_at_taau_boundary() {
        let result = advance_phase(TAU - 0.01, 1.0, 0.1);
        assert!(result < 0.1);
        assert!(result > 0.0);
    }
}
