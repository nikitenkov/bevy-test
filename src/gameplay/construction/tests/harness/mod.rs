mod apps;
mod bootstrap;
mod placement;
mod read_model;
mod resources;
mod workstation_buffers;

pub use self::apps::{
    bootstrapped_construction_app, isolated_construction_app, scheduled_construction_app,
};
pub use self::bootstrap::{
    ensure_construction_catalog_resource, insert_construction_catalog_resource,
    install_building_materialization_test_runtime,
    install_construction_site_materialization_test_runtime,
    install_workstation_buffer_test_runtime,
};
pub use self::placement::{run_place_scripted_building_order, run_spawn_test_construction_site};
pub use self::read_model::collect_structure_view;
pub use self::resources::{cooked_fish, sticks, stone, wood_logs};
pub use self::workstation_buffers::{
    workstation_buffer_entities, workstation_output_inventory_mut,
    workstation_station_stock_inventory_mut, workstation_workbench_entities,
};
use crate::prelude::*;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::{LogLevel, ScheduleLabel};

    fn require_unambiguous_schedule(app: &mut App, label: impl ScheduleLabel) {
        app.edit_schedule(label, |schedule| {
            let mut settings = schedule.get_build_settings();
            settings.ambiguity_detection = LogLevel::Error;
            schedule.set_build_settings(settings);
        });
    }

    #[test]
    fn isolated_construction_app_has_no_unresolved_update_ambiguities() {
        let mut app = isolated_construction_app();

        require_unambiguous_schedule(&mut app, Update);
        app.update();
    }

    #[test]
    fn scheduled_construction_app_has_no_unresolved_update_ambiguities() {
        let mut app = scheduled_construction_app();

        require_unambiguous_schedule(&mut app, Update);
        app.update();
    }
}
