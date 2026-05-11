pub mod assets;
pub mod identity;
pub mod loading;
pub mod node_catalog;
pub mod nodes;
pub mod pipeline;
pub mod reservation_purposes;
pub mod resource_catalog;
pub mod taxonomy;
pub mod validation;

#[cfg(test)]
mod tests;

pub use loading::CatalogLoadError;

pub use identity::{
    AuthoredId, FoodPreferenceTier, HarvestAccessRequirementId, LoosePileVisualKind,
    ProductionSupportActivity, ProductionSupportPosture, ResourceConcept, ResourceDefinition,
    ResourceFamily, ResourceFamilyId, ResourceIconId, ResourceIconRef, ResourceId,
    ResourcePresentation, ResourceProductionSupport, ResourceSemanticGroupId, ResourceSemanticId,
    ResourceSpoilage, ResourceTargetUiPresentation, ResourceUiPresentation,
};

pub use node_catalog::NodeCatalog;
pub use nodes::{
    ForestWoodLifecycleLayer, ForestWoodLifecycleMembership, HarvestAccessRequirement,
    HarvestToolProfile, HarvestWorkProfile, ResourceNodeDefinition, ResourceNodeFacetDefinition,
    ResourceNodeKind, ResourceNodePresentationFamily, ResourceNodeRole, ResourceNodeStock,
    ResourceNodeVisualProfile, ResourceSelector, WholeNodeRespawnPolicy,
    resource_node_visual_profile,
};
pub use pipeline::StableIdCatalog;
pub use resource_catalog::ResourceCatalog;
pub use taxonomy::{
    ResourceTaxonomyFamilyRule, ResourceTaxonomyGroupRequirement, ResourceTaxonomyPolicy,
    ResourceTaxonomyPolicyAsset, ResourceTaxonomyRequirementAsset, ResourceTaxonomySemanticGroup,
    ResourceTaxonomySemanticGroupAsset, compile_policy, validate_catalog,
};
pub use validation::validate_catalog_relationships;
