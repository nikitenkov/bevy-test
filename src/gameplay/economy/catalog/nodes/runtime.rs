use bevy::reflect::TypePath;

use super::authored::{ForestLifecyclePolicy, ForestWoodLifecycleMembership};
use super::{
    HarvestAccessRequirement, ResourceNodeFacetDefinition, ResourceNodePresentationFamily,
    ResourceSelector, WholeNodeRespawnPolicy,
};
use crate::gameplay::economy::AuthoredRenewalSpec;
use crate::gameplay::economy::catalog::AuthoredId;
use crate::prelude::*;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceNodeStock {
    pub resource: ResourceId,
    pub remaining: u32,
}

impl ResourceNodeStock {
    pub const fn new(resource: ResourceId, remaining: u32) -> Self {
        Self {
            resource,
            remaining,
        }
    }

    pub const fn resource(self) -> ResourceId {
        self.resource
    }

    pub const fn remaining(self) -> u32 {
        self.remaining
    }

    pub fn is_resource<R>(self, resource: R) -> bool
    where
        R: Into<ResourceId>,
    {
        self.resource == resource.into()
    }

    pub const fn is_depleted(self) -> bool {
        self.remaining == 0
    }

    pub const fn set_remaining(&mut self, remaining: u32) {
        self.remaining = remaining;
    }

    pub const fn remaining_mut(&mut self) -> &mut u32 {
        &mut self.remaining
    }

    pub const fn clear_remaining(&mut self) {
        self.set_remaining(0);
    }

    pub const fn clamp_remaining(&mut self, max_remaining: u32) {
        if self.remaining > max_remaining {
            self.set_remaining(max_remaining);
        }
    }

    pub fn take(&mut self, amount: u32) -> u32 {
        let harvested = self.remaining.min(amount);
        self.remaining -= harvested;
        harvested
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceNodeKindTag;

pub type ResourceNodeKind = AuthoredId<ResourceNodeKindTag>;

impl Default for ResourceNodeKind {
    fn default() -> Self {
        Self::from_raw(0)
    }
}

impl ResourceNodeKind {
    pub fn label(self, node_catalog: &NodeCatalog) -> &str {
        self.definition(node_catalog).label()
    }

    pub fn key(self, node_catalog: &NodeCatalog) -> &str {
        node_catalog.key(self)
    }

    pub fn definition(self, node_catalog: &NodeCatalog) -> &ResourceNodeDefinition {
        node_catalog.definition(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceNodeRoleTag;

pub type ResourceNodeRole = AuthoredId<ResourceNodeRoleTag>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceNodeDefinition {
    kind: ResourceNodeKind,
    label: String,
    presentation_family: ResourceNodePresentationFamily,
    occupies_cell: bool,
    whole_node_respawn: Option<WholeNodeRespawnPolicy>,
    forest_lifecycle: Option<ForestLifecyclePolicy>,
    forest_wood_lifecycle: Option<ForestWoodLifecycleMembership>,
    facets: Box<[ResourceNodeFacetDefinition]>,
    roles: Box<[ResourceNodeRole]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResourceNodeLifecycleDefinition {
    pub whole_node_respawn: Option<WholeNodeRespawnPolicy>,
    pub forest_lifecycle: Option<ForestLifecyclePolicy>,
    pub forest_wood_lifecycle: Option<ForestWoodLifecycleMembership>,
}

impl ResourceNodeDefinition {
    pub fn new(
        kind: ResourceNodeKind,
        label: String,
        presentation_family: ResourceNodePresentationFamily,
        occupies_cell: bool,
        lifecycle: ResourceNodeLifecycleDefinition,
        facets: Box<[ResourceNodeFacetDefinition]>,
        roles: Box<[ResourceNodeRole]>,
    ) -> Self {
        Self {
            kind,
            label,
            presentation_family,
            occupies_cell,
            whole_node_respawn: lifecycle.whole_node_respawn,
            forest_lifecycle: lifecycle.forest_lifecycle,
            forest_wood_lifecycle: lifecycle.forest_wood_lifecycle,
            facets,
            roles,
        }
    }

    pub const fn kind(&self) -> ResourceNodeKind {
        self.kind
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub const fn presentation_family(&self) -> ResourceNodePresentationFamily {
        self.presentation_family
    }

    pub const fn occupies_cell(&self) -> bool {
        self.occupies_cell
    }

    pub const fn whole_node_respawn_policy(&self) -> Option<WholeNodeRespawnPolicy> {
        self.whole_node_respawn
    }

    pub const fn forest_lifecycle_policy(&self) -> Option<ForestLifecyclePolicy> {
        self.forest_lifecycle
    }

    pub fn forest_wood_lifecycle(&self) -> Option<&ForestWoodLifecycleMembership> {
        self.forest_wood_lifecycle.as_ref()
    }

    pub fn facet_definitions(&self) -> &[ResourceNodeFacetDefinition] {
        &self.facets
    }

    pub fn roles(&self) -> &[ResourceNodeRole] {
        &self.roles
    }

    pub fn facets(&self) -> impl Iterator<Item = ResourceNodeFacetDefinition> + Clone + '_ {
        self.facet_definitions().iter().copied()
    }

    pub fn facet_count(&self) -> usize {
        self.facets.len()
    }

    pub fn has_role(&self, role: ResourceNodeRole) -> bool {
        self.roles().contains(&role)
    }

    pub fn accepts_resource(&self, resource: ResourceId) -> bool {
        self.facets()
            .any(|facet| facet.resource().accepts(resource))
    }

    pub fn accepts_stock(&self, stock: ResourceNodeStock) -> bool {
        self.accepts_resource(stock.resource())
    }

    pub fn accepts_access_requirement(&self, access: HarvestAccessRequirement) -> bool {
        self.facets().any(|facet| facet.access() == access)
    }

    pub fn accepts_any_resource(&self) -> bool {
        self.facets()
            .any(|facet| matches!(facet.resource(), ResourceSelector::Any))
    }

    pub fn authored_stock_for(
        &self,
        resource: ResourceId,
        remaining: u32,
    ) -> Option<ResourceNodeStock> {
        self.accepts_resource(resource)
            .then_some(ResourceNodeStock::new(resource, remaining))
    }

    pub fn authored_renewal_for(&self, resource: ResourceId) -> Option<AuthoredRenewalSpec> {
        self.exact_facet_definition_for_resource(resource)
            .and_then(ResourceNodeFacetDefinition::renewal_spec)
    }

    pub fn facet_definition_for_resource(
        &self,
        resource: ResourceId,
    ) -> Option<ResourceNodeFacetDefinition> {
        self.facets()
            .find(|facet| facet.resource().accepts(resource))
    }

    pub fn exact_facet_definition_for_resource(
        &self,
        resource: ResourceId,
    ) -> Option<ResourceNodeFacetDefinition> {
        self.facets().find(|facet| {
            facet
                .resource_key()
                .is_some_and(|expected| expected == resource)
        })
    }

    pub fn has_explicit_forest_lifecycle_facets(&self) -> bool {
        self.facets()
            .any(ResourceNodeFacetDefinition::drives_forest_lifecycle)
    }

    pub fn forest_lifecycle_facet_for_resource(
        &self,
        resource: ResourceId,
    ) -> Option<ResourceNodeFacetDefinition> {
        let facet = self.facet_definition_for_resource(resource)?;
        (!self.has_explicit_forest_lifecycle_facets() || facet.drives_forest_lifecycle())
            .then_some(facet)
    }

    pub fn primary_fixed_resource(&self) -> Option<ResourceId> {
        self.facets()
            .find_map(ResourceNodeFacetDefinition::resource_key)
    }
}
