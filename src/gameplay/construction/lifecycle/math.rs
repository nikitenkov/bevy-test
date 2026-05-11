use super::super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionMaterialProgress {
    pub resource: ResourceId,
    pub delivered: u32,
    pub required: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionOutstandingMaterial {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct ConstructionSiteLifecycle<'a> {
    total_work: u16,
    requirements: &'a ConstructionMaterialRequirements,
    inventory: &'a Inventory,
    remaining_work: RemainingConstructionWork,
    active_builder_limit: ActiveBuilderLimit,
    active_builders: ActiveBuilders,
}

impl<'a> ConstructionSiteLifecycle<'a> {
    pub const fn new(
        total_work: u16,
        requirements: &'a ConstructionMaterialRequirements,
        inventory: &'a Inventory,
        remaining_work: RemainingConstructionWork,
        active_builder_limit: ActiveBuilderLimit,
        active_builders: ActiveBuilders,
    ) -> Self {
        Self {
            total_work,
            requirements,
            inventory,
            remaining_work,
            active_builder_limit,
            active_builders,
        }
    }

    pub const fn from_total_work(
        total_work: u16,
        requirements: &'a ConstructionMaterialRequirements,
        inventory: &'a Inventory,
        remaining_work: RemainingConstructionWork,
        active_builder_limit: ActiveBuilderLimit,
        active_builders: ActiveBuilders,
    ) -> Self {
        Self::new(
            total_work,
            requirements,
            inventory,
            remaining_work,
            active_builder_limit,
            active_builders,
        )
    }

    #[cfg(test)]
    pub fn from_components(
        construction_catalog: &ConstructionCatalog,
        target: &BuildingContentId,
        requirements: &'a ConstructionMaterialRequirements,
        inventory: &'a Inventory,
        remaining_work: RemainingConstructionWork,
        active_builder_limit: Option<ActiveBuilderLimit>,
        active_builders: Option<ActiveBuilders>,
    ) -> Self {
        Self::try_from_components(
            construction_catalog,
            target,
            requirements,
            inventory,
            remaining_work,
            active_builder_limit,
            active_builders,
        )
        .unwrap_or_else(|error| panic!("{error}"))
    }

    pub fn try_from_components(
        construction_catalog: &ConstructionCatalog,
        target: &BuildingContentId,
        requirements: &'a ConstructionMaterialRequirements,
        inventory: &'a Inventory,
        remaining_work: RemainingConstructionWork,
        active_builder_limit: Option<ActiveBuilderLimit>,
        active_builders: Option<ActiveBuilders>,
    ) -> Result<Self, ConstructionLookupError> {
        Ok(Self::from_total_work(
            resolve_site_total_work(construction_catalog, target)?,
            requirements,
            inventory,
            remaining_work,
            active_builder_limit.unwrap_or(ActiveBuilderLimit(0)),
            active_builders.unwrap_or_default(),
        ))
    }

    pub const fn inventory(self) -> &'a Inventory {
        self.inventory
    }

    pub const fn remaining_work(self) -> RemainingConstructionWork {
        self.remaining_work
    }

    pub const fn active_builder_limit(self) -> ActiveBuilderLimit {
        self.active_builder_limit
    }

    pub const fn active_builders(self) -> ActiveBuilders {
        self.active_builders
    }

    pub const fn total_work(self) -> u16 {
        self.total_work
    }

    pub fn completed_work(self) -> u16 {
        self.total_work().saturating_sub(self.remaining_work.0)
    }

    pub fn available_builder_slots(self) -> u8 {
        self.active_builder_limit
            .0
            .saturating_sub(self.active_builders.0.min(self.active_builder_limit.0))
    }

    pub fn delivered_amount(self, resource: ResourceId) -> u32 {
        self.inventory
            .amount(resource)
            .min(self.requirements.required_amount(resource))
    }

    pub fn outstanding_amount(self, resource: ResourceId) -> u32 {
        self.requirements
            .required_amount(resource)
            .saturating_sub(self.delivered_amount(resource))
    }

    pub fn is_fully_supplied(self) -> bool {
        self.requirements
            .iter()
            .all(|cost| self.outstanding_amount(cost.resource) == 0)
    }

    pub fn state(self) -> ConstructionState {
        if self.remaining_work.0 == 0 {
            return ConstructionState::Completed;
        }

        if !self.is_fully_supplied() {
            return ConstructionState::Planned;
        }

        let active_builders = self.active_builders.0.min(self.active_builder_limit.0);
        if active_builders > 0 {
            ConstructionState::UnderConstruction
        } else {
            ConstructionState::Supplied
        }
    }

    pub fn accepted_material(self, resource: ResourceId, amount: u32) -> u32 {
        self.outstanding_amount(resource).min(amount)
    }

    pub fn accepted_work(self, work: u16) -> u16 {
        if !self.is_fully_supplied() || self.remaining_work.0 == 0 {
            return 0;
        }

        self.remaining_work.0.min(work)
    }

    pub fn should_promote(self, has_building: bool) -> bool {
        self.state() == ConstructionState::Completed && !has_building
    }

    pub fn material_progress(self) -> impl Iterator<Item = ConstructionMaterialProgress> + 'a {
        self.requirements
            .iter()
            .map(move |cost| ConstructionMaterialProgress {
                resource: cost.resource,
                delivered: self.delivered_amount(cost.resource),
                required: cost.amount,
            })
    }

    pub fn outstanding_materials(
        self,
    ) -> impl Iterator<Item = ConstructionOutstandingMaterial> + 'a {
        self.requirements.iter().filter_map(move |cost| {
            let amount = self.outstanding_amount(cost.resource);
            (amount > 0).then_some(ConstructionOutstandingMaterial {
                resource: cost.resource,
                amount,
            })
        })
    }
}

fn resolve_site_total_work(
    construction_catalog: &ConstructionCatalog,
    target: &BuildingContentId,
) -> Result<u16, ConstructionLookupError> {
    Ok(construction_catalog
        .lookup_definition(target)?
        .construction
        .required_work)
}
