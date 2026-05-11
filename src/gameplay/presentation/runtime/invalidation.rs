use super::dirty::PresentationDirty;
use crate::gameplay::ai::{
    InsideBuilding, LifeState, MoveToTarget, NavigationRoute, PhysicalPosition,
    PreviousPhysicalPosition,
};
use crate::gameplay::construction::components::{
    ActiveBuilderLimit, ActiveBuilders, ConstructionMaterialRequirements, PublicStorageCapacity,
    RemainingConstructionWork,
};
use crate::gameplay::economy::{Inventory, ResourceNodeKind, ResourceNodeStock, StorageAccess};
use crate::gameplay::farming::{
    CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::jobs::{
    ClaimedByWorker, JobDestination, JobKind, JobLifecycle, JobRecipe, JobRecipeExecutionContext,
    JobResourceAmount, JobSource, JobWorkAmount,
};
use crate::gameplay::presentation::placeholder::StructurePlaceholderProfile;
use crate::gameplay::presentation::runtime::animation::{
    CitizenAnimationContext, CitizenAnimationState, CitizenPresentationState, WalkerAnimationState,
    WalkerPresentation,
};
use crate::gameplay::presentation::runtime::selection::PickVolumeTarget;
use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, ConstructionSite, SettlementJob, StarterStash,
};
use crate::gameplay::world::{
    GridPosition, GridRect, HarvestFacet, HarvestFacets, MapDimensions, ResourceNode, TerrainKind,
    Wildlife, WildlifeSpeciesId, WorldMap,
};
use crate::prelude::*;

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PresentationRemovalDirty {
    lanes: PresentationDirty,
    selection_owner_removed: bool,
}

impl PresentationRemovalDirty {
    pub fn mark(&mut self, lanes: PresentationDirty) {
        self.lanes.insert(lanes);
    }

    pub fn take(&mut self, lanes: PresentationDirty) -> PresentationDirty {
        let taken = self.lanes & lanes;
        self.lanes.remove(lanes);
        taken
    }

    pub fn mark_selection_owner_removed(&mut self) {
        self.selection_owner_removed = true;
        self.mark(PresentationDirty::SELECTION_PICK_VOLUMES | PresentationDirty::SELECTION_MARKER);
    }

    pub fn take_selection_owner_removed(&mut self) -> bool {
        std::mem::take(&mut self.selection_owner_removed)
    }
}

trait PresentationRemovalReaction {
    fn mark(dirty: &mut PresentationRemovalDirty);
}

struct AnimationWalkerMask;

impl PresentationRemovalReaction for AnimationWalkerMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(
            PresentationDirty::WALKER_ANIMATION
                | PresentationDirty::CITIZEN_ANIMATION
                | PresentationDirty::CITIZEN_PRESENTATION,
        );
    }
}

struct AnimationCitizenMask;

impl PresentationRemovalReaction for AnimationCitizenMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::CITIZEN_ANIMATION | PresentationDirty::CITIZEN_PRESENTATION);
    }
}

struct AnimationCitizenPresentationMask;

impl PresentationRemovalReaction for AnimationCitizenPresentationMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::CITIZEN_PRESENTATION);
    }
}

struct FamilyCitizenMask;

impl PresentationRemovalReaction for FamilyCitizenMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::CITIZEN_VISUALS);
    }
}

struct FamilyWildlifeMask;

impl PresentationRemovalReaction for FamilyWildlifeMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::WILDLIFE_VISUALS);
    }
}

struct FamilyActorStateMask;

impl PresentationRemovalReaction for FamilyActorStateMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::CITIZEN_VISUALS | PresentationDirty::WILDLIFE_VISUALS);
    }
}

struct FamilySpatialMask;

impl PresentationRemovalReaction for FamilySpatialMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(
            PresentationDirty::CITIZEN_VISUALS
                | PresentationDirty::WILDLIFE_VISUALS
                | PresentationDirty::BUILDING_VISUALS
                | PresentationDirty::CONSTRUCTION_SITE_VISUALS
                | PresentationDirty::STARTER_STASH_VISUALS
                | PresentationDirty::RESOURCE_NODE_VISUALS,
        );
    }
}

struct FamilyBuildingMask;

impl PresentationRemovalReaction for FamilyBuildingMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::BUILDING_VISUALS);
    }
}

struct FamilyStructureMask;

impl PresentationRemovalReaction for FamilyStructureMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(
            PresentationDirty::BUILDING_VISUALS | PresentationDirty::CONSTRUCTION_SITE_VISUALS,
        );
    }
}

struct FamilyConstructionMask;

impl PresentationRemovalReaction for FamilyConstructionMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::CONSTRUCTION_SITE_VISUALS);
    }
}

struct FamilyConstructionAndJobsMask;

impl PresentationRemovalReaction for FamilyConstructionAndJobsMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::CONSTRUCTION_SITE_VISUALS | PresentationDirty::JOB_VISUALS);
    }
}

struct FamilyStarterStashMask;

impl PresentationRemovalReaction for FamilyStarterStashMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::STARTER_STASH_VISUALS);
    }
}

struct FamilyResourceNodeMask;

impl PresentationRemovalReaction for FamilyResourceNodeMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::RESOURCE_NODE_VISUALS);
    }
}

struct FamilyFieldMask;

impl PresentationRemovalReaction for FamilyFieldMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::FIELD_VISUALS);
    }
}

struct FamilyJobMask;

impl PresentationRemovalReaction for FamilyJobMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::JOB_VISUALS);
    }
}

struct SelectionPickVolumesMask;

impl PresentationRemovalReaction for SelectionPickVolumesMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::SELECTION_PICK_VOLUMES);
    }
}

struct SelectionMarkerMask;

impl PresentationRemovalReaction for SelectionMarkerMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::SELECTION_MARKER);
    }
}

struct SelectionOwnerMask;

impl PresentationRemovalReaction for SelectionOwnerMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark_selection_owner_removed();
    }
}

struct TerrainSurfaceMask;

impl PresentationRemovalReaction for TerrainSurfaceMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::TERRAIN_SURFACE);
    }
}

struct TerrainFeaturesMask;

impl PresentationRemovalReaction for TerrainFeaturesMask {
    fn mark(dirty: &mut PresentationRemovalDirty) {
        dirty.mark(PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES);
    }
}

fn register_removed_component_observer_for_app<
    T: Component,
    M: PresentationRemovalReaction + 'static,
>(
    app: &mut App,
) {
    app.add_observer(mark_removed_component::<T, M>);
}

#[cfg(test)]
fn register_removed_component_observer_for_world<
    T: Component,
    M: PresentationRemovalReaction + 'static,
>(
    world: &mut World,
) {
    world.add_observer(mark_removed_component::<T, M>);
}

fn mark_removed_component<T: Component, M: PresentationRemovalReaction>(
    _trigger: On<Remove, T>,
    mut dirty: ResMut<PresentationRemovalDirty>,
) {
    M::mark(&mut dirty);
}

fn mark_removed_grid_rect_terrain_dirty(
    trigger: On<Remove, GridRect>,
    markers: Query<(
        Has<crate::gameplay::world::StarterClearing>,
        Has<TerrainKind>,
    )>,
    mut dirty: ResMut<PresentationRemovalDirty>,
) {
    let Ok((starter_clearing, terrain_feature)) = markers.get(trigger.entity) else {
        return;
    };

    if starter_clearing {
        dirty.mark(PresentationDirty::TERRAIN_SURFACE);
    }
    if terrain_feature {
        dirty.mark(PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES);
    }
}

pub fn register_presentation_invalidation_observers(app: &mut App) {
    register_removed_component_observer_for_app::<WalkerPresentation, AnimationWalkerMask>(app);
    register_removed_component_observer_for_app::<PhysicalPosition, AnimationWalkerMask>(app);
    register_removed_component_observer_for_app::<PreviousPhysicalPosition, AnimationWalkerMask>(
        app,
    );
    register_removed_component_observer_for_app::<GridPosition, AnimationWalkerMask>(app);
    register_removed_component_observer_for_app::<LifeState, AnimationWalkerMask>(app);
    register_removed_component_observer_for_app::<MoveToTarget, AnimationWalkerMask>(app);
    register_removed_component_observer_for_app::<NavigationRoute, AnimationWalkerMask>(app);
    register_removed_component_observer_for_app::<Citizen, AnimationCitizenMask>(app);
    register_removed_component_observer_for_app::<CitizenAnimationContext, AnimationCitizenMask>(
        app,
    );
    register_removed_component_observer_for_app::<Inventory, AnimationCitizenMask>(app);
    register_removed_component_observer_for_app::<WalkerAnimationState, AnimationCitizenMask>(app);
    register_removed_component_observer_for_app::<
        CitizenAnimationState,
        AnimationCitizenPresentationMask,
    >(app);

    register_removed_component_observer_for_app::<Citizen, FamilyCitizenMask>(app);
    register_removed_component_observer_for_app::<Wildlife, FamilyWildlifeMask>(app);
    register_removed_component_observer_for_app::<Building, FamilyBuildingMask>(app);
    register_removed_component_observer_for_app::<ConstructionSite, FamilyConstructionMask>(app);
    register_removed_component_observer_for_app::<StarterStash, FamilyStarterStashMask>(app);
    register_removed_component_observer_for_app::<ResourceNode, FamilyResourceNodeMask>(app);
    register_removed_component_observer_for_app::<CultivatedField, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<SettlementJob, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<InsideBuilding, FamilyActorStateMask>(app);
    register_removed_component_observer_for_app::<LifeState, FamilyActorStateMask>(app);
    register_removed_component_observer_for_app::<CitizenPresentationState, FamilyCitizenMask>(app);
    register_removed_component_observer_for_app::<WalkerAnimationState, FamilyWildlifeMask>(app);
    register_removed_component_observer_for_app::<PhysicalPosition, FamilyActorStateMask>(app);
    register_removed_component_observer_for_app::<GridPosition, FamilySpatialMask>(app);
    register_removed_component_observer_for_app::<WildlifeSpeciesId, FamilyWildlifeMask>(app);
    register_removed_component_observer_for_app::<
        crate::gameplay::settlement::Building,
        FamilyBuildingMask,
    >(app);
    register_removed_component_observer_for_app::<StructurePlaceholderProfile, FamilyStructureMask>(
        app,
    );
    register_removed_component_observer_for_app::<ConstructionTarget, FamilyConstructionMask>(app);
    register_removed_component_observer_for_app::<
        ConstructionMaterialRequirements,
        FamilyConstructionMask,
    >(app);
    register_removed_component_observer_for_app::<Inventory, FamilyConstructionMask>(app);
    register_removed_component_observer_for_app::<RemainingConstructionWork, FamilyConstructionMask>(
        app,
    );
    register_removed_component_observer_for_app::<ActiveBuilderLimit, FamilyConstructionMask>(app);
    register_removed_component_observer_for_app::<ActiveBuilders, FamilyConstructionMask>(app);
    register_removed_component_observer_for_app::<BelongsToSettlement, FamilyConstructionAndJobsMask>(
        app,
    );
    register_removed_component_observer_for_app::<ResourceNodeKind, FamilyResourceNodeMask>(app);
    register_removed_component_observer_for_app::<HarvestFacets, FamilyResourceNodeMask>(app);
    register_removed_component_observer_for_app::<HarvestFacet, FamilyResourceNodeMask>(app);
    register_removed_component_observer_for_app::<ResourceNodeStock, FamilyResourceNodeMask>(app);
    register_removed_component_observer_for_app::<FieldCrop, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<FieldCellStates, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<FieldFootprint, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<FieldLifecycleStage, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<FieldSeasonalWorkState, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<FieldHarvestState, FamilyFieldMask>(app);
    register_removed_component_observer_for_app::<JobKind, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobLifecycle, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobSource, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobDestination, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<ClaimedByWorker, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobResourceAmount, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobWorkAmount, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobRecipe, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<JobRecipeExecutionContext, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<StorageAccess, FamilyJobMask>(app);
    register_removed_component_observer_for_app::<PublicStorageCapacity, FamilyJobMask>(app);

    register_removed_component_observer_for_app::<WorldMap, TerrainSurfaceMask>(app);
    register_removed_component_observer_for_app::<MapDimensions, TerrainSurfaceMask>(app);
    register_removed_component_observer_for_app::<
        crate::gameplay::world::StarterClearing,
        TerrainSurfaceMask,
    >(app);
    register_removed_component_observer_for_app::<TerrainKind, TerrainFeaturesMask>(app);
    app.add_observer(mark_removed_grid_rect_terrain_dirty);

    register_removed_component_observer_for_app::<PickVolumeTarget, SelectionPickVolumesMask>(app);
    register_removed_component_observer_for_app::<Citizen, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<Wildlife, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<Building, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<BuildingPlaceholder, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<ConstructionSite, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<StarterStash, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<ResourceNode, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<CultivatedField, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<SettlementJob, SelectionOwnerMask>(app);
    register_removed_component_observer_for_app::<PhysicalPosition, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<GridPosition, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<ConstructionTarget, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<WildlifeSpeciesId, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<FieldFootprint, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<BelongsToSettlement, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobKind, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobLifecycle, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobSource, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobDestination, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<ClaimedByWorker, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobResourceAmount, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobWorkAmount, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobRecipe, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<JobRecipeExecutionContext, SelectionMarkerMask>(
        app,
    );
    register_removed_component_observer_for_app::<StorageAccess, SelectionMarkerMask>(app);
    register_removed_component_observer_for_app::<PublicStorageCapacity, SelectionMarkerMask>(app);
}

#[cfg(test)]
pub fn register_presentation_invalidation_observers_for_test(world: &mut World) {
    register_removed_component_observer_for_world::<WalkerPresentation, AnimationWalkerMask>(world);
    register_removed_component_observer_for_world::<PhysicalPosition, AnimationWalkerMask>(world);
    register_removed_component_observer_for_world::<PreviousPhysicalPosition, AnimationWalkerMask>(
        world,
    );
    register_removed_component_observer_for_world::<GridPosition, AnimationWalkerMask>(world);
    register_removed_component_observer_for_world::<LifeState, AnimationWalkerMask>(world);
    register_removed_component_observer_for_world::<MoveToTarget, AnimationWalkerMask>(world);
    register_removed_component_observer_for_world::<NavigationRoute, AnimationWalkerMask>(world);
    register_removed_component_observer_for_world::<Citizen, AnimationCitizenMask>(world);
    register_removed_component_observer_for_world::<CitizenAnimationContext, AnimationCitizenMask>(
        world,
    );
    register_removed_component_observer_for_world::<Inventory, AnimationCitizenMask>(world);
    register_removed_component_observer_for_world::<WalkerAnimationState, AnimationCitizenMask>(
        world,
    );
    register_removed_component_observer_for_world::<
        CitizenAnimationState,
        AnimationCitizenPresentationMask,
    >(world);

    register_removed_component_observer_for_world::<Citizen, FamilyCitizenMask>(world);
    register_removed_component_observer_for_world::<Wildlife, FamilyWildlifeMask>(world);
    register_removed_component_observer_for_world::<Building, FamilyBuildingMask>(world);
    register_removed_component_observer_for_world::<ConstructionSite, FamilyConstructionMask>(
        world,
    );
    register_removed_component_observer_for_world::<StarterStash, FamilyStarterStashMask>(world);
    register_removed_component_observer_for_world::<ResourceNode, FamilyResourceNodeMask>(world);
    register_removed_component_observer_for_world::<CultivatedField, FamilyFieldMask>(world);
    register_removed_component_observer_for_world::<SettlementJob, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<InsideBuilding, FamilyActorStateMask>(world);
    register_removed_component_observer_for_world::<LifeState, FamilyActorStateMask>(world);
    register_removed_component_observer_for_world::<CitizenPresentationState, FamilyCitizenMask>(
        world,
    );
    register_removed_component_observer_for_world::<WalkerAnimationState, FamilyWildlifeMask>(
        world,
    );
    register_removed_component_observer_for_world::<PhysicalPosition, FamilyActorStateMask>(world);
    register_removed_component_observer_for_world::<GridPosition, FamilySpatialMask>(world);
    register_removed_component_observer_for_world::<WildlifeSpeciesId, FamilyWildlifeMask>(world);
    register_removed_component_observer_for_world::<
        crate::gameplay::settlement::Building,
        FamilyBuildingMask,
    >(world);
    register_removed_component_observer_for_world::<StructurePlaceholderProfile, FamilyStructureMask>(
        world,
    );
    register_removed_component_observer_for_world::<ConstructionTarget, FamilyConstructionMask>(
        world,
    );
    register_removed_component_observer_for_world::<
        ConstructionMaterialRequirements,
        FamilyConstructionMask,
    >(world);
    register_removed_component_observer_for_world::<Inventory, FamilyConstructionMask>(world);
    register_removed_component_observer_for_world::<
        RemainingConstructionWork,
        FamilyConstructionMask,
    >(world);
    register_removed_component_observer_for_world::<ActiveBuilderLimit, FamilyConstructionMask>(
        world,
    );
    register_removed_component_observer_for_world::<ActiveBuilders, FamilyConstructionMask>(world);
    register_removed_component_observer_for_world::<
        BelongsToSettlement,
        FamilyConstructionAndJobsMask,
    >(world);
    register_removed_component_observer_for_world::<ResourceNodeKind, FamilyResourceNodeMask>(
        world,
    );
    register_removed_component_observer_for_world::<HarvestFacets, FamilyResourceNodeMask>(world);
    register_removed_component_observer_for_world::<HarvestFacet, FamilyResourceNodeMask>(world);
    register_removed_component_observer_for_world::<ResourceNodeStock, FamilyResourceNodeMask>(
        world,
    );
    register_removed_component_observer_for_world::<FieldCrop, FamilyFieldMask>(world);
    register_removed_component_observer_for_world::<FieldFootprint, FamilyFieldMask>(world);
    register_removed_component_observer_for_world::<FieldLifecycleStage, FamilyFieldMask>(world);
    register_removed_component_observer_for_world::<FieldSeasonalWorkState, FamilyFieldMask>(world);
    register_removed_component_observer_for_world::<FieldHarvestState, FamilyFieldMask>(world);
    register_removed_component_observer_for_world::<JobKind, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobLifecycle, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobSource, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobDestination, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<ClaimedByWorker, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobResourceAmount, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobWorkAmount, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobRecipe, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<JobRecipeExecutionContext, FamilyJobMask>(
        world,
    );
    register_removed_component_observer_for_world::<StorageAccess, FamilyJobMask>(world);
    register_removed_component_observer_for_world::<PublicStorageCapacity, FamilyJobMask>(world);

    register_removed_component_observer_for_world::<WorldMap, TerrainSurfaceMask>(world);
    register_removed_component_observer_for_world::<MapDimensions, TerrainSurfaceMask>(world);
    register_removed_component_observer_for_world::<
        crate::gameplay::world::StarterClearing,
        TerrainSurfaceMask,
    >(world);
    register_removed_component_observer_for_world::<TerrainKind, TerrainFeaturesMask>(world);
    world.add_observer(mark_removed_grid_rect_terrain_dirty);

    register_removed_component_observer_for_world::<PickVolumeTarget, SelectionPickVolumesMask>(
        world,
    );
    register_removed_component_observer_for_world::<Citizen, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<Wildlife, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<Building, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<BuildingPlaceholder, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<ConstructionSite, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<StarterStash, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<ResourceNode, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<CultivatedField, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<SettlementJob, SelectionOwnerMask>(world);
    register_removed_component_observer_for_world::<PhysicalPosition, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<GridPosition, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<ConstructionTarget, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<WildlifeSpeciesId, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<FieldFootprint, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<BelongsToSettlement, SelectionMarkerMask>(
        world,
    );
    register_removed_component_observer_for_world::<JobKind, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobLifecycle, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobSource, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobDestination, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<ClaimedByWorker, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobResourceAmount, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobWorkAmount, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobRecipe, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<JobRecipeExecutionContext, SelectionMarkerMask>(
        world,
    );
    register_removed_component_observer_for_world::<StorageAccess, SelectionMarkerMask>(world);
    register_removed_component_observer_for_world::<PublicStorageCapacity, SelectionMarkerMask>(
        world,
    );
}
