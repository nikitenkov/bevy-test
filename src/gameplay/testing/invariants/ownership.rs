use super::*;

pub fn collect_missing_settlement_ownership_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    collect_missing_belongs_to_settlement::<Citizen>(world, "citizen", violations);
    collect_missing_belongs_to_settlement::<Building>(world, "building", violations);
    collect_missing_belongs_to_settlement::<ConstructionSite>(
        world,
        "construction site",
        violations,
    );
    collect_missing_belongs_to_settlement::<SettlementJob>(world, "settlement job", violations);
    collect_missing_belongs_to_settlement::<ResourceReservation>(
        world,
        "resource reservation",
        violations,
    );
}

fn collect_missing_belongs_to_settlement<T: Component>(
    world: &mut World,
    label: &str,
    violations: &mut Vec<String>,
) {
    let entities = {
        let mut query = world.query_filtered::<Entity, (With<T>, Without<BelongsToSettlement>)>();
        query.iter(world).collect::<Vec<_>>()
    };

    for entity in entities {
        violations.push(format!(
            "{label} {} is missing BelongsToSettlement",
            describe_entity(world, entity)
        ));
    }
}
