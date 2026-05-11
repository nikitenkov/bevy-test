//! World runtime owns the shared exploration and discovery contract.
//!
//! - `discovered` cells are persistent faction knowledge revealed by citizens.
//! - `currently visible` cells are transient citizen vision and may shrink when no citizen can still
//!   see them.
//! - Player camera movement does not reveal terrain or sources.
//! - Static world sources such as resource nodes and fishing spots become simulation-valid after
//!   discovery and stay known afterward.
//! - Dynamic wildlife must be currently visible to remain a valid hunt target.
//! - Debug full vision is presentation-only and must not mutate discovery, reservations, or AI/job
//!   validity.

pub mod bootstrap;
mod game_time;
mod map;
mod navigation;
pub mod runtime;
pub mod season;
pub mod spatial;
mod spawn_region;
mod terrain;
pub mod wildlife;

use crate::prelude::*;

/// Presentation-only debug view for exploration-aware visuals and tooling.
///
/// This resource must never affect simulation knowledge, reservations, or AI/job validity.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ExplorationPresentationMode {
    #[default]
    Normal,
    DebugFullVision,
}

impl ExplorationPresentationMode {
    pub const fn is_debug_full_vision(self) -> bool {
        matches!(self, Self::DebugFullVision)
    }

    pub fn set_debug_full_vision(&mut self, enabled: bool) {
        *self = if enabled {
            Self::DebugFullVision
        } else {
            Self::Normal
        };
    }

    pub fn toggle(&mut self) {
        self.set_debug_full_vision(!self.is_debug_full_vision());
    }
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        game_time::GameplayClockPolicy::configure_runtime(app);
        app.init_resource::<terrain::TerrainRegistry>()
            .init_resource::<wildlife::WildlifeSpeciesRegistry>()
            .init_resource::<spawn_region::SpawnRegionRegistry>()
            .init_resource::<navigation::PathfindingRuntimeContext>()
            .init_resource::<ExplorationPresentationMode>()
            .add_plugins(bootstrap::WorldBootstrapPlugin)
            .add_plugins(runtime::WorldRuntimePlugin)
            .add_plugins(wildlife::WildlifeLifecyclePlugin)
            .add_plugins(wildlife::WildlifeReproductionPlugin)
            .init_resource::<game_time::GameTimeConfig>()
            .init_resource::<spatial::SpatialIndex>()
            .add_systems(
                FixedUpdate,
                spatial::update_spatial_index.in_set(GameplaySimulationSet::World),
            )
            .add_systems(
                FixedUpdate,
                (
                    season::advance_world_season,
                    season::sync_season_from_game_time.after(season::advance_world_season),
                )
                    .in_set(GameplaySimulationSet::World),
            );
    }
}

pub use bootstrap::{
    ScenarioRegistry, SelectedScenarioId, SelectedStartVariant, SelectedStartVariantDiagnostics,
    StartVariantEntry, StartVariantKind, StartVariantRegistry, preset_ids, scenario_ids,
};
pub use game_time::{
    GameTickContext, GameTime, GameTimeConfig, GameTimeDuration, GameTimer, GameplayClockPolicy,
};
pub use map::{
    GridPosition, GridRect, MapDimensions, NavigationBlocker, NavigationGrid, SettlementSpawnSlot,
    TerrainCell, TerrainSurfaceDescriptor, TerrainSurfaceKind, WorldMap,
};
pub use navigation::{
    NavigationPath, PathfindingRuntimeContext, RasterizedFootprint, WorldFootprint,
};
pub use runtime::{
    Carcass, CarcassDrop, DynamicBlocker, FaunaHabitat, FaunaWaterAccess, ForestLifecycleStage,
    ForestStandRecoveryProfile, ForestStandRecoverySchedule, ForestStandRecoveryState,
    FreshCarcassDanger, FrontierSelectionPolicy, HarvestFacet, HarvestFacetOf, HarvestFacetSeed,
    HarvestFacets, HarvestSourceFacetState, HarvestSourceFacetsState, HarvestSourceResolver,
    HarvestSourceResourceState, HarvestSourceState, InsertOptional, NeutralOwnership,
    PendingWholeNodeRespawn, ResourceNode, ResourceNodeBlocker, ResourceNodeBlockerOptions,
    ResourceNodeHarvestAccessState, ResourceNodeRootBundle, SpawnRegion, StarterClearing,
    TerrainFixture, WholeNodeRespawnTemplate, Wildlife, WorldExplorationPolicy,
    WorldExplorationRead, WorldExplorationRevealOutcome, WorldExplorationRuntimePlugin,
    WorldExplorationSet, WorldExplorationState, dominant_resource_node_blocker,
    resource_node_blocker, resource_node_interaction_cells, spawn_forest_sapling,
    spawn_forest_stump, spawn_resource_node_with_stage,
};
pub use season::{Season, WORLD_CALENDAR, WorldCalendar, WorldSeasonState};
pub use spatial::SpatialIndex;
pub use spawn_region::{
    SpawnRegionAdjacencyRule, SpawnRegionDescriptor, SpawnRegionKind, SpawnRegionRegistry,
    SpawnRegionSlotPolicy,
};
pub use terrain::{
    TerrainDescriptor, TerrainKind, TerrainNavigationClass, TerrainRegistry, TerrainSurfaceMetadata,
};
pub use wildlife::{
    BelongsToHerd, FaunaHerd, FaunaHerdActiveCounts, FaunaHerdCapacity, FaunaHerdId, FaunaHerdKey,
    FaunaHerdMembers, JuvenilePredatorFollowAdultCandidate, JuvenilePredatorFollowTarget,
    WildlifeCarryingCapacityHints, WildlifeHuntProfile, WildlifeLitterSizeRange,
    WildlifeReproductionProfile, WildlifeSexRatio, WildlifeSpeciesDefinition, WildlifeSpeciesId,
    WildlifeSpeciesRegistry, WildlifeStageHuntPolicy, WildlifeStageHuntProfile, active_herd_counts,
    active_herd_counts_with_pregnancy, cleanup_inactive_herd_memberships,
    is_active_adult_fauna_member, is_active_herd_member, requires_juvenile_predator_follow_target,
    select_juvenile_predator_follow_adult, wildlife_visual_families,
};

pub mod testing;

#[cfg(test)]
mod tests;
