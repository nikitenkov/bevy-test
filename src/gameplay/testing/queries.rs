use crate::gameplay::settlement::BelongsToSettlement;
use crate::prelude::*;

pub fn settlement_entity_count<T: Component>(world: &mut World, settlement: Entity) -> usize {
    world
        .query::<(&T, &BelongsToSettlement)>()
        .iter(world)
        .filter(|(_marker, belongs_to)| belongs_to.settlement() == settlement)
        .count()
}

pub fn find_named_settlement_entity<T: Component>(
    world: &mut World,
    settlement: Entity,
    target: &str,
) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &Name, &BelongsToSettlement), With<T>>()
        .iter(world)
        .find(|(_, name, belongs_to)| {
            belongs_to.settlement() == settlement && name.as_str() == target
        })
        .map(|(entity, _, _)| entity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::settlement::{Citizen, Household};

    #[test]
    fn settlement_entity_count_only_counts_entities_in_requested_settlement() {
        let mut world = World::new();
        let alpha = world.spawn_empty().id();
        let beta = world.spawn_empty().id();
        world.spawn((Citizen, BelongsToSettlement(alpha)));
        world.spawn((Citizen, BelongsToSettlement(alpha)));
        world.spawn((Citizen, BelongsToSettlement(beta)));
        world.spawn((Household, BelongsToSettlement(alpha)));

        assert_eq!(settlement_entity_count::<Citizen>(&mut world, alpha), 2);
        assert_eq!(settlement_entity_count::<Citizen>(&mut world, beta), 1);
        assert_eq!(settlement_entity_count::<Household>(&mut world, alpha), 1);
    }

    #[test]
    fn find_named_settlement_entity_respects_name_type_and_settlement() {
        let mut world = World::new();
        let alpha = world.spawn_empty().id();
        let beta = world.spawn_empty().id();
        let alpha_citizen = world
            .spawn((Citizen, Name::new("Aster"), BelongsToSettlement(alpha)))
            .id();
        world.spawn((Citizen, Name::new("Aster"), BelongsToSettlement(beta)));
        world.spawn((Household, BelongsToSettlement(alpha)));

        assert_eq!(
            find_named_settlement_entity::<Citizen>(&mut world, alpha, "Aster"),
            Some(alpha_citizen)
        );
        assert_eq!(
            find_named_settlement_entity::<Citizen>(&mut world, alpha, "Missing"),
            None
        );
    }
}
