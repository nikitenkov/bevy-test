use super::super::super::runtime::BuildingCapabilityRegistry;
use super::super::asset::{
    BuildingLandmarkRoleId, ConstructionCatalogAsset, ConstructionCatalogLoadError,
    load_construction_catalog_asset_from_assets,
};
use super::super::validation::build_authored_building_definition;
use super::definitions::BuildingDefinition;
use super::identity::{BuildingContentId, ConstructionLookupError};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionCatalogEntry {
    id: BuildingContentId,
    definition: Arc<BuildingDefinition>,
}

impl ConstructionCatalogEntry {
    pub fn id(&self) -> &BuildingContentId {
        &self.id
    }

    pub fn definition(&self) -> &BuildingDefinition {
        &self.definition
    }

    pub fn definition_arc(&self) -> Arc<BuildingDefinition> {
        Arc::clone(&self.definition)
    }
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ConstructionCatalog {
    entries: Box<[ConstructionCatalogEntry]>,
    by_id: HashMap<BuildingContentId, usize>,
    by_landmark_role: HashMap<BuildingLandmarkRoleId, Box<[usize]>>,
}

impl ConstructionCatalog {
    pub fn load(
        resource_catalog: &ResourceCatalog,
        recipe_catalog: &RecipeCatalog,
        capability_registry: &BuildingCapabilityRegistry,
    ) -> Result<Self, ConstructionCatalogLoadError> {
        let asset = load_construction_catalog_asset_from_assets()?;
        Self::from_authored_asset(asset, resource_catalog, recipe_catalog, capability_registry)
    }

    pub fn from_asset(
        asset: &ConstructionCatalogAsset,
        resource_catalog: &ResourceCatalog,
        recipe_catalog: &RecipeCatalog,
        capability_registry: &BuildingCapabilityRegistry,
    ) -> Result<Self, ConstructionCatalogLoadError> {
        Self::from_authored_asset(
            asset.clone(),
            resource_catalog,
            recipe_catalog,
            capability_registry,
        )
    }

    pub fn from_asset_with_defaults(
        asset: &ConstructionCatalogAsset,
        resource_catalog: &ResourceCatalog,
        recipe_catalog: &RecipeCatalog,
    ) -> Result<Self, ConstructionCatalogLoadError> {
        let capability_registry = BuildingCapabilityRegistry::with_builtin_handlers();
        Self::from_authored_asset(
            asset.clone(),
            resource_catalog,
            recipe_catalog,
            &capability_registry,
        )
    }

    pub fn entries(&self) -> impl Iterator<Item = &ConstructionCatalogEntry> {
        self.entries.iter()
    }

    pub fn entry(&self, content_id: &BuildingContentId) -> Option<&ConstructionCatalogEntry> {
        self.by_id
            .get(content_id)
            .map(|index| &self.entries[*index])
    }

    pub fn default_building_content_id_for_landmark_role(
        &self,
        role: &BuildingLandmarkRoleId,
    ) -> Option<&BuildingContentId> {
        self.building_content_ids_for_landmark_role(role).next()
    }

    pub fn building_content_ids_for_landmark_role(
        &self,
        role: &BuildingLandmarkRoleId,
    ) -> impl Iterator<Item = &BuildingContentId> + '_ {
        self.by_landmark_role
            .get(role)
            .into_iter()
            .flatten()
            .map(|index| self.entries[*index].id())
    }

    fn lookup_entry(
        &self,
        content_id: &BuildingContentId,
    ) -> Result<&ConstructionCatalogEntry, ConstructionLookupError> {
        self.entry(content_id)
            .ok_or_else(|| ConstructionLookupError::MissingBuildingData {
                content_id: content_id.clone(),
            })
    }

    pub fn definition(&self, content_id: &BuildingContentId) -> Option<&BuildingDefinition> {
        self.entry(content_id)
            .map(ConstructionCatalogEntry::definition)
    }

    pub fn lookup_definition(
        &self,
        content_id: &BuildingContentId,
    ) -> Result<&BuildingDefinition, ConstructionLookupError> {
        self.lookup_entry(content_id)
            .map(ConstructionCatalogEntry::definition)
    }

    pub fn lookup_definition_arc(
        &self,
        content_id: &BuildingContentId,
    ) -> Result<Arc<BuildingDefinition>, ConstructionLookupError> {
        self.lookup_entry(content_id)
            .map(ConstructionCatalogEntry::definition_arc)
    }

    pub fn material_requirements_for_id(
        &self,
        content_id: &BuildingContentId,
    ) -> Option<ConstructionMaterialRequirements> {
        self.definition(content_id).map(|def| {
            ConstructionMaterialRequirements::new(def.construction.material_costs.clone())
        })
    }

    pub fn lookup_material_requirements(
        &self,
        content_id: &BuildingContentId,
    ) -> Result<ConstructionMaterialRequirements, ConstructionLookupError> {
        self.lookup_definition(content_id).map(|def| {
            ConstructionMaterialRequirements::new(def.construction.material_costs.clone())
        })
    }

    pub fn building_footprint(
        &self,
        content_id: &BuildingContentId,
        anchor: GridPosition,
        cell_size: u16,
    ) -> Option<WorldFootprint> {
        self.definition(content_id).map(|definition| {
            WorldFootprint::from_grid_anchor(anchor, definition.footprint, cell_size)
        })
    }

    pub fn lookup_building_footprint(
        &self,
        content_id: &BuildingContentId,
        anchor: GridPosition,
        cell_size: u16,
    ) -> Result<WorldFootprint, ConstructionLookupError> {
        Ok(WorldFootprint::from_grid_anchor(
            anchor,
            self.lookup_definition(content_id)?.footprint,
            cell_size,
        ))
    }

    fn from_authored_asset(
        asset: ConstructionCatalogAsset,
        resource_catalog: &ResourceCatalog,
        recipe_catalog: &RecipeCatalog,
        capability_registry: &BuildingCapabilityRegistry,
    ) -> Result<Self, ConstructionCatalogLoadError> {
        let authored_buildings = asset.into_buildings();
        let mut seen_ids = HashSet::with_capacity(authored_buildings.len());
        let mut entries: Vec<ConstructionCatalogEntry> =
            Vec::with_capacity(authored_buildings.len());
        let mut by_id = HashMap::with_capacity(authored_buildings.len());
        let mut by_landmark_role: HashMap<BuildingLandmarkRoleId, Vec<usize>> = HashMap::new();

        for authored in authored_buildings {
            let content_id = BuildingContentId::from(authored.id.clone());
            if !seen_ids.insert(content_id.clone()) {
                return Err(ConstructionCatalogLoadError::DuplicateId {
                    id: authored.id.into_boxed_str(),
                });
            }
            let definition = build_authored_building_definition(
                &authored,
                resource_catalog,
                recipe_catalog,
                capability_registry,
            )?;

            let entry_index = entries.len();
            for landmark_role in definition.landmark_roles() {
                by_landmark_role
                    .entry(landmark_role.clone())
                    .or_default()
                    .push(entry_index);
            }
            entries.push(ConstructionCatalogEntry {
                id: content_id.clone(),
                definition: Arc::new(definition),
            });
            by_id.insert(content_id, entry_index);
        }

        Ok(Self {
            entries: entries.into_boxed_slice(),
            by_id,
            by_landmark_role: by_landmark_role
                .into_iter()
                .map(|(role, indexes)| (role, indexes.into_boxed_slice()))
                .collect(),
        })
    }
}
