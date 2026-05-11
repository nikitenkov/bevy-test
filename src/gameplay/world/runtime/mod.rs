mod blockers;
mod dynamic_blockers;
mod exploration;
mod harvest_query;
mod navigation_sync;
mod resource_nodes;

use crate::prelude::*;

pub struct WorldRuntimePlugin;

impl Plugin for WorldRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(exploration::WorldExplorationRuntimePlugin)
            .add_plugins(navigation_sync::NavigationSyncPlugin);
    }
}

pub use blockers::{
    ResourceNodeBlocker, ResourceNodeBlockerOptions, ResourceNodeHarvestAccessState,
    dominant_resource_node_blocker, resource_node_blocker, resource_node_blocker_priority,
    resource_node_interaction_cells,
};
pub use dynamic_blockers::DynamicBlocker;
pub use exploration::{
    FrontierSelectionPolicy, WorldExplorationPolicy, WorldExplorationRead,
    WorldExplorationRevealOutcome, WorldExplorationRuntimePlugin, WorldExplorationSet,
    WorldExplorationState, living_citizen_reveal_sources,
};
pub use harvest_query::{
    HarvestSourceFacetState, HarvestSourceFacetsState, HarvestSourceResolver,
    HarvestSourceResourceState, HarvestSourceState,
};
pub use navigation_sync::{NavigationSyncSet, PendingDynamicNavigationBlocker};
pub use resource_nodes::{
    Carcass, CarcassDrop, FaunaHabitat, FaunaWaterAccess, ForestLifecycleStage,
    ForestStandRecoveryProfile, ForestStandRecoverySchedule, ForestStandRecoveryState,
    FreshCarcassDanger, HarvestFacet, HarvestFacetBundle, HarvestFacetOf, HarvestFacetSeed,
    HarvestFacets, InsertOptional, NeutralOwnership, PendingWholeNodeRespawn, ResourceNode,
    ResourceNodeRootBundle, ResourceNodeSpawnOptions, SpawnRegion, StarterClearing, TerrainFixture,
    WholeNodeRespawnTemplate, Wildlife, spawn_forest_sapling, spawn_forest_stump,
    spawn_harvest_facet, spawn_resource_node, spawn_resource_node_with_stage,
};
