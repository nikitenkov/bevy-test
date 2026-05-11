use crate::gameplay::construction::prelude::BuildingDefinitionQuery;
use crate::gameplay::world::HarvestFacetOf;
use crate::prelude::{NodeCatalog, *};

#[derive(SystemParam)]
pub struct EntityNamingQueries<'w, 's> {
    building_definitions: BuildingDefinitionQuery<'w, 's>,
    node_catalog: Res<'w, NodeCatalog>,
    wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
    harvest_facet_owner: Query<'w, 's, &'static HarvestFacetOf>,
    names: Query<'w, 's, &'static Name>,
    construction_target: Query<'w, 's, &'static ConstructionTarget>,
    building_placeholder: Query<'w, 's, (), With<BuildingPlaceholder>>,
    starter_stash: Query<'w, 's, (), With<StarterStash>>,
    resource_node_kind: Query<'w, 's, &'static ResourceNodeKind>,
    storage_access: Query<'w, 's, &'static StorageAccess>,
    fauna_species: Query<'w, 's, &'static WildlifeSpeciesId>,
    sex: Query<'w, 's, &'static LivingSex>,
}

impl EntityNamingQueries<'_, '_> {
    pub fn entity_name(&self, entity: Entity) -> String {
        if let Ok(owner) = self.harvest_facet_owner.get(entity) {
            return self.entity_name(owner.owner());
        }
        if let Ok(name) = self.names.get(entity) {
            return name.to_string();
        }
        if let Ok(species) = self.fauna_species.get(entity) {
            let label = self.wildlife_registry.label(*species);
            let sex = self.sex.get(entity).copied().unwrap_or(LivingSex::Male);
            return format!("{label} ({sex})");
        }
        if let Ok(target) = self.construction_target.get(entity) {
            return crate::gameplay::labels::construction_site_label(
                self.building_definitions.catalog(),
                Some(target),
                entity,
            );
        }
        if let Some(definition) = self.building_definitions.definition(entity) {
            return definition.label.to_string();
        } else if let Some(building) = self.building_definitions.get_building(entity) {
            return building.content_id().to_string();
        }
        if self.building_placeholder.get(entity).is_ok() {
            return format!("Building {}", entity.index());
        }
        if self.starter_stash.get(entity).is_ok() {
            return "Starter Stash".to_string();
        }
        if let Ok(kind) = self.resource_node_kind.get(entity) {
            return self.node_catalog.display_label(*kind);
        }
        if self
            .storage_access
            .get(entity)
            .is_ok_and(|access| *access == StorageAccess::Public)
        {
            return "Public Storage".to_string();
        }

        format!("Entity {}", entity.index())
    }
}

#[cfg(test)]
mod tests;
