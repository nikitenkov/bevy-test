use super::super::*;
use super::{
    ConstructionMaterialProgress, ConstructionOutstandingMaterial, ConstructionSiteLifecycle,
};

// PartialEq on Arc<BuildingDefinition> compares by content (not pointer), preserving
// the same equality semantics as the previous owned BuildingDefinition field.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionSiteSnapshot {
    pub site: Entity,
    pub settlement: Entity,
    pub position: Option<GridPosition>,
    pub target: BuildingContentId,
    pub definition: Arc<BuildingDefinition>,
    pub requirements: ConstructionMaterialRequirements,
    pub inventory: Inventory,
    pub remaining_work: RemainingConstructionWork,
    pub active_builder_limit: ActiveBuilderLimit,
    pub active_builders: ActiveBuilders,
    pub name: Option<Name>,
}

pub struct ConstructionSiteComponents<'a> {
    pub site: Entity,
    pub settlement: Entity,
    pub position: Option<GridPosition>,
    pub target: BuildingContentId,
    pub requirements: &'a ConstructionMaterialRequirements,
    pub inventory: &'a Inventory,
    pub remaining_work: RemainingConstructionWork,
    pub active_builder_limit: Option<ActiveBuilderLimit>,
    pub active_builders: Option<ActiveBuilders>,
    pub name: Option<&'a Name>,
}

fn resolve_site_definition(
    construction_catalog: &ConstructionCatalog,
    target: &BuildingContentId,
) -> Result<Arc<BuildingDefinition>, ConstructionLookupError> {
    construction_catalog.lookup_definition_arc(target)
}

pub trait ConstructionSiteView {
    fn definition(&self) -> &BuildingDefinition;

    fn requirements(&self) -> &ConstructionMaterialRequirements;

    fn inventory(&self) -> &Inventory;

    fn remaining_work(&self) -> RemainingConstructionWork;

    fn active_builder_limit(&self) -> ActiveBuilderLimit;

    fn active_builders(&self) -> ActiveBuilders;

    fn lifecycle(&self) -> ConstructionSiteLifecycle<'_> {
        ConstructionSiteLifecycle::from_total_work(
            self.definition().construction.required_work,
            self.requirements(),
            self.inventory(),
            self.remaining_work(),
            self.active_builder_limit(),
            self.active_builders(),
        )
    }

    fn state(&self) -> ConstructionState {
        self.lifecycle().state()
    }

    fn total_work(&self) -> u16 {
        self.definition().construction.required_work
    }

    fn completed_work(&self) -> u16 {
        self.lifecycle().completed_work()
    }

    fn available_builder_slots(&self) -> u8 {
        self.lifecycle().available_builder_slots()
    }

    fn outstanding_amount(&self, resource: ResourceId) -> Option<u32> {
        self.requirements()
            .iter()
            .find(|cost| cost.resource == resource)
            .map(|_| self.lifecycle().outstanding_amount(resource))
    }

    fn material_progress(&self) -> impl Iterator<Item = ConstructionMaterialProgress> + '_ {
        self.lifecycle().material_progress()
    }

    fn outstanding_materials(&self) -> impl Iterator<Item = ConstructionOutstandingMaterial> + '_ {
        self.lifecycle().outstanding_materials()
    }
}

impl ConstructionSiteSnapshot {
    #[cfg(test)]
    pub fn from_components(
        construction_catalog: &ConstructionCatalog,
        components: ConstructionSiteComponents<'_>,
    ) -> Self {
        Self::try_from_components(construction_catalog, components)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    pub fn try_from_components(
        construction_catalog: &ConstructionCatalog,
        components: ConstructionSiteComponents<'_>,
    ) -> Result<Self, ConstructionLookupError> {
        Ok(Self {
            site: components.site,
            settlement: components.settlement,
            position: components.position,
            definition: resolve_site_definition(construction_catalog, &components.target)?,
            target: components.target,
            requirements: components.requirements.clone(),
            inventory: components.inventory.clone(),
            remaining_work: components.remaining_work,
            active_builder_limit: components
                .active_builder_limit
                .unwrap_or(ActiveBuilderLimit(0)),
            active_builders: components.active_builders.unwrap_or_default(),
            name: components.name.cloned(),
        })
    }
}

impl ConstructionSiteView for ConstructionSiteSnapshot {
    fn definition(&self) -> &BuildingDefinition {
        &self.definition
    }

    fn requirements(&self) -> &ConstructionMaterialRequirements {
        &self.requirements
    }

    fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    fn remaining_work(&self) -> RemainingConstructionWork {
        self.remaining_work
    }

    fn active_builder_limit(&self) -> ActiveBuilderLimit {
        self.active_builder_limit
    }

    fn active_builders(&self) -> ActiveBuilders {
        self.active_builders
    }
}
