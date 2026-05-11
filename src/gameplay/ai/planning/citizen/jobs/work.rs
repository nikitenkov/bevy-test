use super::*;
use crate::prelude::{GameTimeConfig, GameTimeDuration};

pub fn chunk_work_amount(work_amount: JobWorkAmount, limit: u16) -> JobWorkAmount {
    JobWorkAmount(work_amount.0.min(limit))
}

pub fn fixed_step_work_duration(
    work_amount: JobWorkAmount,
    fixed_steps_per_work_unit: u16,
    game_time_config: &GameTimeConfig,
) -> GameTimeDuration {
    JobWorkAmount(work_amount.0.saturating_mul(fixed_steps_per_work_unit))
        .as_game_duration(game_time_config)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK_CHUNK_LIMIT: u16 = 10;

    #[test]
    fn chunk_work_amount_leaves_work_below_limit_uncapped() {
        assert_eq!(chunk_work_amount(JobWorkAmount(5), WORK_CHUNK_LIMIT).0, 5);
    }

    #[test]
    fn chunk_work_amount_caps_work_at_limit() {
        assert_eq!(
            chunk_work_amount(JobWorkAmount(WORK_CHUNK_LIMIT + 5), WORK_CHUNK_LIMIT).0,
            WORK_CHUNK_LIMIT
        );
    }

    #[test]
    fn fixed_step_work_duration_scales_with_steps_per_unit() {
        let config = GameTimeConfig::default();
        let one_step = fixed_step_work_duration(JobWorkAmount(1), 1, &config);
        let two_steps = fixed_step_work_duration(JobWorkAmount(1), 2, &config);
        assert!(two_steps.as_hours_f32() > one_step.as_hours_f32());
        assert!((two_steps.as_hours_f32() - 2.0 * one_step.as_hours_f32()).abs() < 1e-6);
    }

    #[test]
    fn fixed_step_work_duration_scales_with_work_amount() {
        let config = GameTimeConfig::default();
        let one_unit = fixed_step_work_duration(JobWorkAmount(1), 2, &config);
        let three_units = fixed_step_work_duration(JobWorkAmount(3), 2, &config);
        assert!((three_units.as_hours_f32() - 3.0 * one_unit.as_hours_f32()).abs() < 1e-6);
    }

    #[test]
    fn fixed_step_work_duration_returns_zero_for_zero_work() {
        let config = GameTimeConfig::default();
        let duration = fixed_step_work_duration(JobWorkAmount(0), 2, &config);
        assert_eq!(duration.as_hours_f32(), 0.0);
    }
}
