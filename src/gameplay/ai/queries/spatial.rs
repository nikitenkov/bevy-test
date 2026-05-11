use super::super::*;

#[derive(QueryData)]
pub struct SpatialEntityQuery {
    pub facet_of: Option<&'static world::HarvestFacetOf>,
    pub physical_position: Option<&'static PhysicalPosition>,
    pub grid_position: Option<&'static world::GridPosition>,
    pub building: Option<&'static Building>,
    pub construction_target: Option<&'static ConstructionTarget>,
}

#[derive(SystemParam)]
pub struct SpatialQueries<'w, 's> {
    pub construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    pub exploration: Option<Res<'w, world::WorldExplorationState>>,
    pub navigation: Query<'w, 's, &'static world::NavigationGrid, With<world::WorldMap>>,
    pub spatial: Query<'w, 's, SpatialEntityQuery>,
}

impl<'w, 's> SpatialQueries<'w, 's> {
    pub fn navigation_grid(&self) -> Option<&world::NavigationGrid> {
        self.navigation.single().ok()
    }

    pub fn grid_position(&self, entity: Entity) -> Option<world::GridPosition> {
        self.spatial.get(entity).ok()?.grid_position.copied()
    }

    pub fn exploration_read(&self) -> Option<world::WorldExplorationRead<'_>> {
        if let Some(exploration) = self.exploration.as_deref() {
            return Some(world::WorldExplorationRead::from_state(exploration));
        }

        self.navigation_grid().map(|navigation| {
            world::WorldExplorationRead::legacy_full_visibility_for_tests(navigation.dimensions())
        })
    }

    pub fn living_agent_grid_cell(&self, agent: Entity) -> Option<world::GridPosition> {
        let entity = self.spatial.get(agent).ok()?;
        if let Some(position) = entity.physical_position.copied()
            && let Some(navigation) = self.navigation_grid()
            && let Some(cell) = navigation.world_to_cell(position.0)
        {
            return Some(cell);
        }

        entity.grid_position.copied()
    }

    pub fn entity_grid_rect(&self, entity: Entity) -> Option<world::GridRect> {
        let navigation = self.navigation.single().ok()?;
        entity_grid_rect_from_queries(
            entity,
            navigation,
            self.construction_catalog.as_deref()?,
            &self.spatial,
        )
    }
}

pub fn storage_distance(
    anchor: Option<world::GridPosition>,
    position: Option<world::GridPosition>,
    entity: Entity,
) -> (u32, u64) {
    let distance = anchor
        .zip(position)
        .map_or(u32::MAX / 2, |(anchor, position)| {
            anchor.manhattan_distance(position)
        });
    (distance, entity.to_bits())
}

pub fn grid_rect_from_anchor(
    construction_catalog: &ConstructionCatalog,
    anchor: world::GridPosition,
    building: Option<&Building>,
    construction_target: Option<&ConstructionTarget>,
) -> Option<world::GridRect> {
    if let Some(building) = building
        && let Some(definition) = construction_catalog.definition(building.content_id())
    {
        return Some(world::GridRect::new(
            anchor.0.x,
            anchor.0.y,
            definition.footprint.x,
            definition.footprint.y,
        ));
    }

    if let Some(target) = construction_target {
        let footprint = construction_catalog.definition(&target.0)?.footprint;
        return Some(world::GridRect::new(
            anchor.0.x,
            anchor.0.y,
            footprint.x,
            footprint.y,
        ));
    }

    Some(world::GridRect::new(anchor.0.x, anchor.0.y, 1, 1))
}

#[allow(clippy::type_complexity)]
pub fn entity_grid_rect_from_queries(
    entity: Entity,
    navigation: &world::NavigationGrid,
    construction_catalog: &ConstructionCatalog,
    spatial_entities: &Query<'_, '_, SpatialEntityQuery>,
) -> Option<world::GridRect> {
    let entity = spatial_entities.get(entity).ok()?;

    if let Some(owner) = entity.facet_of {
        return entity_grid_rect_from_queries(
            owner.owner(),
            navigation,
            construction_catalog,
            spatial_entities,
        );
    }

    let anchor = entity
        .physical_position
        .and_then(|position| navigation.world_to_cell(position.0))
        .or_else(|| entity.grid_position.copied())?;

    grid_rect_from_anchor(
        construction_catalog,
        anchor,
        entity.building,
        entity.construction_target,
    )
}

pub fn citizen_anchor(
    grid_position: Option<world::GridPosition>,
    physical_position: Option<PhysicalPosition>,
) -> Vec2 {
    if let Some(grid_position) = grid_position {
        return grid_position.coords().as_vec2() + Vec2::splat(0.5);
    }

    physical_position.map_or(Vec2::ZERO, |position| position.0)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::construction::prelude::BuildingContentId;

    #[test]
    fn grid_rect_from_anchor_returns_none_for_unknown_construction_target() {
        let mut world = World::new();
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
        let catalog = world.resource::<ConstructionCatalog>();

        let rect = grid_rect_from_anchor(
            catalog,
            world::GridPosition::new(3, 5),
            None,
            Some(&ConstructionTarget(BuildingContentId::from(
                "missing_building",
            ))),
        );

        assert!(rect.is_none());
    }

    #[test]
    fn exploration_read_falls_back_to_legacy_full_visibility_when_state_is_missing() {
        let mut world = World::new();
        world.insert_resource(crate::gameplay::construction::test_construction_catalog());
        world.spawn((
            world::WorldMap,
            world::NavigationGrid::new(UVec2::new(4, 3), 1),
        ));
        let mut system_state = SystemState::<SpatialQueries>::new(&mut world);
        let queries = system_state.get(&world);

        let exploration = queries.exploration_read().expect("exploration read");

        assert!(exploration.is_cell_discovered(world::GridPosition::new(3, 2)));
        assert!(exploration.is_rect_visible(world::GridRect::new(1, 1, 2, 1)));
    }
}
