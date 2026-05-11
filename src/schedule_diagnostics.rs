use crate::prelude::*;
use bevy::ecs::schedule::{LogLevel, Schedule};

pub fn configure_development_ambiguity_detection(app: &mut App) {
    if !cfg!(debug_assertions) {
        return;
    }

    app.edit_schedule(Update, apply_ambiguity_detection)
        .edit_schedule(FixedUpdate, apply_ambiguity_detection);
}

fn apply_ambiguity_detection(schedule: &mut Schedule) {
    let mut settings = schedule.get_build_settings();
    settings.ambiguity_detection = LogLevel::Warn;
    settings.use_shortnames = false;
    schedule.set_build_settings(settings);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::ScheduleBuildSettings;

    #[test]
    fn development_ambiguity_detection_targets_update_and_fixed_update() {
        let mut app = App::new();

        configure_development_ambiguity_detection(&mut app);

        let update_settings = app.get_schedule(Update).unwrap().get_build_settings();
        assert_eq!(update_settings.ambiguity_detection, LogLevel::Warn);
        assert!(!update_settings.use_shortnames);

        let fixed_update_settings = app.get_schedule(FixedUpdate).unwrap().get_build_settings();
        assert_eq!(fixed_update_settings.ambiguity_detection, LogLevel::Warn);
        assert!(!fixed_update_settings.use_shortnames);
    }

    #[test]
    fn development_ambiguity_detection_leaves_other_schedules_unchanged() {
        let mut app = App::new();
        app.init_schedule(Startup);

        configure_development_ambiguity_detection(&mut app);

        let startup_settings = app.get_schedule(Startup).unwrap().get_build_settings();
        let default_settings = ScheduleBuildSettings::default();
        assert_eq!(
            startup_settings.ambiguity_detection,
            default_settings.ambiguity_detection
        );
        assert_eq!(
            startup_settings.hierarchy_detection,
            default_settings.hierarchy_detection
        );
        assert_eq!(
            startup_settings.auto_insert_apply_deferred,
            default_settings.auto_insert_apply_deferred
        );
        assert_eq!(
            startup_settings.use_shortnames,
            default_settings.use_shortnames
        );
        assert_eq!(startup_settings.report_sets, default_settings.report_sets);
    }

    #[test]
    fn apply_ambiguity_detection_only_changes_the_expected_build_settings() {
        let mut schedule = Schedule::default();
        let default_settings = schedule.get_build_settings();

        apply_ambiguity_detection(&mut schedule);

        let updated = schedule.get_build_settings();
        assert_eq!(updated.ambiguity_detection, LogLevel::Warn);
        assert!(!updated.use_shortnames);
        assert_eq!(
            updated.hierarchy_detection,
            default_settings.hierarchy_detection
        );
        assert_eq!(
            updated.auto_insert_apply_deferred,
            default_settings.auto_insert_apply_deferred
        );
        assert_eq!(updated.report_sets, default_settings.report_sets);
    }
}
