use super::definitions::BuildingDefinition;
use super::identity::{BuildingContentId, ConstructionLookupError};
use super::storage::ConstructionCatalog;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BuildingDefinitionQueryError {
    #[error("entity {entity:?} does not have a building component")]
    MissingBuildingComponent { entity: Entity },
    #[error(transparent)]
    Lookup(#[from] ConstructionLookupError),
}

#[derive(SystemParam)]
pub struct BuildingDefinitionQuery<'w, 's> {
    catalog: Res<'w, ConstructionCatalog>,
    pub buildings: Query<'w, 's, &'static Building>,
}

impl BuildingDefinitionQuery<'_, '_> {
    pub fn definition(&self, entity: Entity) -> Option<&BuildingDefinition> {
        let building = self.buildings.get(entity).ok()?;
        self.catalog.definition(building.content_id())
    }

    pub fn get_building(&self, entity: Entity) -> Option<&Building> {
        self.buildings.get(entity).ok()
    }

    pub fn lookup_definition(
        &self,
        entity: Entity,
    ) -> Result<&BuildingDefinition, BuildingDefinitionQueryError> {
        let building = self
            .buildings
            .get(entity)
            .map_err(|_| BuildingDefinitionQueryError::MissingBuildingComponent { entity })?;
        self.catalog
            .lookup_definition(building.content_id())
            .map_err(Into::into)
    }

    pub fn catalog(&self) -> &ConstructionCatalog {
        &self.catalog
    }
}

/// Returns unlocked authored entries across the full catalog, including content-only buildings.
pub fn unlocked_building_content_ids<'a>(
    construction_catalog: &'a ConstructionCatalog,
    unlock_state: &'a SettlementUnlockState,
) -> impl Iterator<Item = BuildingContentId> + 'a {
    construction_catalog
        .entries()
        .filter(move |entry| {
            entry
                .definition()
                .unlock
                .as_ref()
                .is_none_or(|unlock| unlock_state.is_unlocked(unlock))
        })
        .map(|entry| entry.id().clone())
}

pub fn is_building_content_unlocked_for_settlement(
    construction_catalog: &ConstructionCatalog,
    unlock_state: &SettlementUnlockState,
    content_id: &BuildingContentId,
) -> bool {
    construction_catalog
        .definition(content_id)
        .is_some_and(|definition| {
            definition
                .unlock
                .as_ref()
                .is_none_or(|unlock| unlock_state.is_unlocked(unlock))
        })
}

pub fn all_known_building_definitions(
    construction_catalog: &ConstructionCatalog,
) -> impl Iterator<Item = &BuildingDefinition> {
    construction_catalog
        .entries()
        .map(|entry| entry.definition())
}

pub fn try_building_footprint(
    construction_catalog: &ConstructionCatalog,
    content_id: impl std::borrow::Borrow<BuildingContentId>,
    anchor: GridPosition,
    cell_size: u16,
) -> Result<WorldFootprint, ConstructionLookupError> {
    let content_id = content_id.borrow();
    construction_catalog.lookup_building_footprint(content_id, anchor, cell_size)
}

#[cfg(test)]
pub fn building_footprint(
    construction_catalog: &ConstructionCatalog,
    content_id: impl std::borrow::Borrow<BuildingContentId>,
    anchor: GridPosition,
    cell_size: u16,
) -> WorldFootprint {
    try_building_footprint(construction_catalog, content_id, anchor, cell_size)
        .unwrap_or_else(|error| panic!("{error}"))
}

#[cfg(test)]
pub fn test_construction_catalog() -> ConstructionCatalog {
    crate::gameplay::catalog::test_gameplay_catalogs().construction_catalog
}
