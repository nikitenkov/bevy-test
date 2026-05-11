use super::*;
use crate::gameplay::construction::components::ActiveWorkstationWorkers;
use crate::gameplay::construction::runtime::capabilities::{
    public_storage_capability_id, workstation_capability_id,
};
use crate::gameplay::construction::workstation::WorkstationBufferEntities;

pub fn collect_building_capability_violations(world: &mut World, violations: &mut Vec<String>) {
    let mut query = world.query::<(Entity, &Building)>();
    let entities: Vec<_> = query
        .iter(world)
        .map(|(entity, building)| (entity, building.content_id().clone()))
        .collect();

    let fallback_catalog = crate::gameplay::catalog::load_gameplay_catalogs_from_assets()
        .expect("runtime invariants should load gameplay catalogs from assets")
        .construction_catalog;
    let construction_catalog = world
        .get_resource::<ConstructionCatalog>()
        .unwrap_or(&fallback_catalog);

    for (entity, content_id) in entities {
        let Some(definition) = construction_catalog.definition(&content_id) else {
            violations.push(format!(
                "building {} references unknown content id {}",
                describe_entity(world, entity),
                content_id.as_str()
            ));
            continue;
        };

        match definition.try_capability(&public_storage_capability_id()) {
            Ok(Some(_)) => {
                if world.get::<Inventory>(entity).is_none() {
                    violations.push(format!(
                        "building {} ({}) has public storage but is missing Inventory",
                        describe_entity(world, entity),
                        content_id.as_str()
                    ));
                }
                if world.get::<StorageAccess>(entity).is_none() {
                    violations.push(format!(
                        "building {} ({}) has public storage but is missing StorageAccess",
                        describe_entity(world, entity),
                        content_id.as_str()
                    ));
                }
            }
            Ok(None) => {}
            Err(error) => violations.push(format!(
                "building {} ({}) has unreadable public storage capability: {error}",
                describe_entity(world, entity),
                content_id.as_str()
            )),
        }

        match definition.try_capability(&workstation_capability_id()) {
            Ok(Some(_)) => {
                let Some(buffer_entities) = world.get::<WorkstationBufferEntities>(entity).copied()
                else {
                    violations.push(format!(
                        "building {} ({}) is a workstation but is missing WorkstationBufferEntities",
                        describe_entity(world, entity),
                        content_id.as_str()
                    ));
                    if world.get::<ActiveWorkstationWorkers>(entity).is_none() {
                        violations.push(format!(
                            "building {} ({}) is a workstation but is missing ActiveWorkstationWorkers",
                            describe_entity(world, entity),
                            content_id.as_str()
                        ));
                    }
                    continue;
                };
                if world.get::<Inventory>(buffer_entities.input()).is_none()
                    || world.get::<Inventory>(buffer_entities.output()).is_none()
                {
                    violations.push(format!(
                        "building {} ({}) is a workstation but is missing workstation buffer inventories",
                        describe_entity(world, entity),
                        content_id.as_str()
                    ));
                }
                if world.get::<ActiveWorkstationWorkers>(entity).is_none() {
                    violations.push(format!(
                        "building {} ({}) is a workstation but is missing ActiveWorkstationWorkers",
                        describe_entity(world, entity),
                        content_id.as_str()
                    ));
                }
            }
            Ok(None) => {}
            Err(error) => violations.push(format!(
                "building {} ({}) has unreadable workstation capability: {error}",
                describe_entity(world, entity),
                content_id.as_str()
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::workstation::{
        WorkstationBufferOwner, WorkstationOutputBuffer, WorkstationStationStock,
    };

    fn test_catalog(world: &mut World) {
        if world.get_resource::<ConstructionCatalog>().is_none() {
            world.insert_resource(crate::gameplay::construction::test_construction_catalog());
        }
    }

    #[test]
    fn collect_building_capability_violations_flags_missing_storage_components() {
        let mut world = World::new();
        test_catalog(&mut world);
        let entity = world
            .spawn((
                Name::new("Broken Storage"),
                Building::new(BuildingContentId::from("storage_hut")),
            ))
            .id();

        // Manually remove required components to simulate a violation
        world.entity_mut(entity).remove::<Inventory>();
        world.entity_mut(entity).remove::<StorageAccess>();

        let mut violations = Vec::new();
        collect_building_capability_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|v| v.contains("has public storage but is missing Inventory")),
            "expected missing Inventory violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|v| v.contains("has public storage but is missing StorageAccess")),
            "expected missing StorageAccess violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_building_capability_violations_flags_missing_workstation_components() {
        let mut world = World::new();
        test_catalog(&mut world);
        let entity = world
            .spawn((
                Name::new("Broken Campfire"),
                Building::new(BuildingContentId::from("campfire")),
            ))
            .id();
        let input = world
            .spawn((
                Inventory::default(),
                WorkstationStationStock,
                WorkstationBufferOwner(entity),
            ))
            .id();
        let output = world
            .spawn((
                Inventory::default(),
                WorkstationOutputBuffer,
                WorkstationBufferOwner(entity),
            ))
            .id();
        world
            .entity_mut(entity)
            .insert(WorkstationBufferEntities::new(input, output));

        // Manually remove required components to simulate a violation
        world
            .entity_mut(entity)
            .remove::<WorkstationBufferEntities>();
        world
            .entity_mut(entity)
            .remove::<ActiveWorkstationWorkers>();

        let mut violations = Vec::new();
        collect_building_capability_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|v| v.contains("is a workstation but is missing WorkstationBufferEntities")),
            "expected missing WorkstationBufferEntities violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|v| v.contains("is a workstation but is missing ActiveWorkstationWorkers")),
            "expected missing ActiveWorkstationWorkers violation, got {violations:?}"
        );
    }

    #[test]
    fn collect_building_capability_violations_passes_for_valid_buildings() {
        let mut world = World::new();
        test_catalog(&mut world);
        world.spawn((
            Name::new("Valid Storage"),
            Building::new(BuildingContentId::from("storage_hut")),
            Inventory::default(),
            StorageAccess::Public,
        ));
        let campfire = world
            .spawn((
                Name::new("Valid Campfire"),
                Building::new(BuildingContentId::from("campfire")),
                ActiveWorkstationWorkers(0),
            ))
            .id();
        let input = world
            .spawn((
                Inventory::default(),
                WorkstationStationStock,
                WorkstationBufferOwner(campfire),
            ))
            .id();
        let output = world
            .spawn((
                Inventory::default(),
                WorkstationOutputBuffer,
                WorkstationBufferOwner(campfire),
            ))
            .id();
        world
            .entity_mut(campfire)
            .insert(WorkstationBufferEntities::new(input, output));

        let mut violations = Vec::new();
        collect_building_capability_violations(&mut world, &mut violations);

        assert!(
            violations.is_empty(),
            "expected no violations, got {violations:?}"
        );
    }
}
