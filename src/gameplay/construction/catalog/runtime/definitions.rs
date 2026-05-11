use super::super::asset::{BuildingLandmarkRoleId, BuildingPlaceholderFamilyId};
use super::capabilities::{
    BuildingCapabilities, BuildingCapabilityId, BuildingCapabilityView, TypedBuildingCapabilityId,
};
use crate::gameplay::construction::ConstructionCapabilityRuntimeError;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialCost {
    pub resource: ResourceId,
    pub amount: u32,
}

impl MaterialCost {
    pub const fn new(resource: ResourceId, amount: u32) -> Self {
        Self { resource, amount }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructionDefinition {
    pub required_work: u16,
    pub active_builder_limit: u8,
    pub work_fixed_steps_per_unit: u16,
    pub material_costs: Arc<[MaterialCost]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildingSemantics {
    landmark_roles: Box<[BuildingLandmarkRoleId]>,
    placeholder_family: Option<BuildingPlaceholderFamilyId>,
}

impl BuildingSemantics {
    pub fn new(
        mut landmark_roles: Vec<BuildingLandmarkRoleId>,
        placeholder_family: Option<BuildingPlaceholderFamilyId>,
    ) -> Self {
        landmark_roles.sort_unstable();
        Self {
            landmark_roles: landmark_roles.into_boxed_slice(),
            placeholder_family,
        }
    }

    pub fn landmark_roles(&self) -> &[BuildingLandmarkRoleId] {
        &self.landmark_roles
    }

    pub fn has_landmark_role(&self, role: &BuildingLandmarkRoleId) -> bool {
        self.landmark_roles.contains(role)
    }

    pub fn placeholder_family(&self) -> Option<&BuildingPlaceholderFamilyId> {
        self.placeholder_family.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildingDefinition {
    pub label: Box<str>,
    pub compact_label: Box<str>,
    pub footprint: UVec2,
    pub visual_scale: Vec3,
    pub max_health: u16,
    pub construction: ConstructionDefinition,
    pub unlock: Option<Unlock>,
    pub semantics: BuildingSemantics,
    pub capabilities: BuildingCapabilities,
}

impl BuildingDefinition {
    pub fn semantics(&self) -> &BuildingSemantics {
        &self.semantics
    }

    pub fn landmark_roles(&self) -> &[BuildingLandmarkRoleId] {
        self.semantics().landmark_roles()
    }

    pub fn has_landmark_role(&self, role: &BuildingLandmarkRoleId) -> bool {
        self.semantics().has_landmark_role(role)
    }

    pub fn placeholder_family(&self) -> Option<&BuildingPlaceholderFamilyId> {
        self.semantics().placeholder_family()
    }

    pub fn capabilities(&self) -> &BuildingCapabilities {
        &self.capabilities
    }

    pub fn capability(
        &self,
        capability_id: &BuildingCapabilityId,
    ) -> Option<BuildingCapabilityView<'_>> {
        self.capabilities().capability(capability_id)
    }

    pub fn has_capability(&self, capability_id: &BuildingCapabilityId) -> bool {
        self.capabilities().contains(capability_id)
    }

    pub fn try_capability<T>(
        &self,
        capability_id: &TypedBuildingCapabilityId<T>,
    ) -> Result<Option<&T>, ConstructionCapabilityRuntimeError>
    where
        T: 'static,
    {
        self.capabilities().try_capability(capability_id)
    }

    pub fn capability_payload<T>(
        &self,
        capability_id: impl Into<BuildingCapabilityId>,
    ) -> Result<Option<&T>, ConstructionCapabilityRuntimeError>
    where
        T: 'static,
    {
        self.capabilities().capability_payload::<T>(capability_id)
    }
}
