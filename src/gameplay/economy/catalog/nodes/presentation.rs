use bevy::reflect::TypePath;

use super::{ResourceNodeDefinition, ResourceNodeKind};
use crate::gameplay::economy::catalog::{AuthoredId, LoosePileVisualKind};
use crate::prelude::{NodeCatalog, ResourceCatalog, ResourceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct ResourceNodePresentationFamilyTag;

pub type ResourceNodePresentationFamily = AuthoredId<ResourceNodePresentationFamilyTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceNodeVisualProfile {
    pub presentation_family: ResourceNodePresentationFamily,
    pub loose_pile_visual: Option<LoosePileVisualKind>,
}

impl ResourceNodeDefinition {
    pub fn resolve_visual_profile(
        &self,
        resource: ResourceId,
        resource_catalog: &ResourceCatalog,
    ) -> Option<ResourceNodeVisualProfile> {
        if !self.accepts_resource(resource) {
            return None;
        }

        let loose_pile_visual = if self.accepts_any_resource() {
            Some(
                resource_catalog
                    .try_definition(resource)?
                    .presentation
                    .loose_pile_visual?,
            )
        } else {
            None
        };
        Some(ResourceNodeVisualProfile {
            presentation_family: self.presentation_family(),
            loose_pile_visual,
        })
    }
}

pub fn resource_node_visual_profile(
    kind: ResourceNodeKind,
    resource: ResourceId,
    node_catalog: &NodeCatalog,
    resource_catalog: &ResourceCatalog,
) -> Option<ResourceNodeVisualProfile> {
    node_catalog
        .try_definition(kind)?
        .resolve_visual_profile(resource, resource_catalog)
}
