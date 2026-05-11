use super::super::*;

pub fn insert_construction_catalog_resource(
    world: &mut World,
    construction_catalog: ConstructionCatalog,
) {
    world.insert_resource(construction_catalog);
}

pub fn ensure_construction_catalog_resource(world: &mut World) {
    if world.get_resource::<ConstructionCatalog>().is_none() {
        insert_construction_catalog_resource(world, test_construction_catalog());
    }
}

pub fn ensure_building_capability_registry_resource(world: &mut World) {
    if world.get_resource::<BuildingCapabilityRegistry>().is_none() {
        world.insert_resource(BuildingCapabilityRegistry::with_builtin_handlers());
    }
}

pub fn install_building_materialization_test_runtime(world: &mut World) {
    ensure_construction_catalog_resource(world);
    ensure_building_capability_registry_resource(world);
    register_building_materialization_observer_for_test(world);
}

pub fn install_construction_site_materialization_test_runtime(world: &mut World) {
    ensure_construction_catalog_resource(world);
    ensure_building_capability_registry_resource(world);
    register_site_materialization_observer_for_test(world);
}

pub fn install_workstation_buffer_test_runtime(world: &mut World) {
    register_workstation_buffer_runtime_for_test(world);
}
