use super::*;

pub fn collect_interior_relationship_violations(world: &mut World, violations: &mut Vec<String>) {
    collect_agents_inside_non_enterable_buildings(world, violations);
    collect_agents_inside_non_building_entities(world, violations);
    collect_dead_agents_inside_buildings(world, violations);
    collect_building_occupants_without_inside_relationship(world, violations);
}

fn collect_agents_inside_non_enterable_buildings(world: &mut World, violations: &mut Vec<String>) {
    let mut query = world.query::<(Entity, &InsideBuilding)>();
    let entries: Vec<(Entity, InsideBuilding)> = query
        .iter(world)
        .map(|(agent, inside)| (agent, *inside))
        .collect();

    for (agent, inside) in entries {
        let building = inside.building();
        let Some(content_id) = world
            .get::<Building>(building)
            .map(|building| building.content_id().clone())
        else {
            continue;
        };

        let enterable = world
            .get::<crate::gameplay::construction::components::Enterable>(building)
            .is_some();

        if !enterable {
            violations.push(format!(
                "agent {} is inside non-enterable building {:?}",
                describe_entity(world, agent),
                content_id.as_str()
            ));
        }
    }
}

fn collect_agents_inside_non_building_entities(world: &mut World, violations: &mut Vec<String>) {
    let mut query = world.query::<(Entity, &InsideBuilding)>();
    let entries: Vec<(Entity, InsideBuilding)> = query
        .iter(world)
        .map(|(agent, inside)| (agent, *inside))
        .collect();

    for (agent, inside) in entries {
        let building = inside.building();
        if world.get::<Building>(building).is_none() {
            violations.push(format!(
                "agent {} has InsideBuilding pointing to non-building entity {}",
                describe_entity(world, agent),
                describe_entity(world, building)
            ));
        }
    }
}

fn collect_dead_agents_inside_buildings(world: &mut World, violations: &mut Vec<String>) {
    let mut query = world.query_filtered::<(Entity, &InsideBuilding), With<LifeState>>();
    let entries: Vec<(Entity, InsideBuilding)> = query
        .iter(world)
        .filter(|(agent, _)| {
            world
                .get::<LifeState>(*agent)
                .is_some_and(|state| *state == LifeState::Dead)
        })
        .map(|(agent, inside)| (agent, *inside))
        .collect();

    for (agent, inside) in entries {
        violations.push(format!(
            "dead agent {} is still inside building {}",
            describe_entity(world, agent),
            describe_entity(world, inside.building())
        ));
    }
}

fn collect_building_occupants_without_inside_relationship(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let mut query = world.query::<(Entity, &BuildingOccupants)>();
    let entries: Vec<(Entity, Vec<Entity>)> = query
        .iter(world)
        .map(|(building, occupants): (Entity, &BuildingOccupants)| {
            (building, occupants.iter().collect())
        })
        .collect();

    for (building, occupants) in entries {
        for occupant in occupants {
            if world.get::<InsideBuilding>(occupant).is_none() {
                violations.push(format!(
                    "building {} lists occupant {} in BuildingOccupants but occupant lacks InsideBuilding",
                    describe_entity(world, building),
                    describe_entity(world, occupant)
                ));
            }
        }
    }
}
