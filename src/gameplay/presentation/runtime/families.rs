mod actors;
mod fields;
mod jobs;
mod resources;
mod stashes;
mod structures;
#[cfg(test)]
mod testing;

use super::super::placeholder::{
    LandmarkVisualPieceSpec, PlaceholderAssets, PlaceholderVisualSpec, configs::PlaceholderConfigs,
};
use super::dirty::{FamilyExplorationPresentationTracker, PresentationDirty};
use super::invalidation::PresentationRemovalDirty;
use super::selection::PickVolumeTarget;
use super::*;
use crate::gameplay::presentation::support::PresentationInteractionMetadata;
use crate::gameplay::{
    ai::{InsideBuilding, LifeState, LivingMaturityStage},
    catalog::ResourceNodePresentationRegistry,
    construction::components::{
        ActiveBuilderLimit, ActiveBuilders, ConstructionMaterialRequirements,
        PublicStorageCapacity, RemainingConstructionWork,
    },
    economy::{
        Inventory, NodeCatalog, ResourceCatalog, ResourceNodeKind, ResourceNodeStock, StorageAccess,
    },
    jobs::{
        ClaimedByWorker, JobDestination, JobKind, JobLifecycle, JobRecipe,
        JobRecipeExecutionContext, JobResourceAmount, JobSource, JobWorkAmount,
    },
    presentation::{
        placeholder::StructurePlaceholderProfile,
        runtime::animation::{CitizenPresentationState, WalkerAnimationState},
    },
    settlement::SettlementJob,
    world::{ForestLifecycleStage, HarvestFacet, HarvestFacets},
};

use self::actors::{CITIZEN_VISUAL_FAMILY, WILDLIFE_VISUAL_FAMILY};
use self::fields::FIELD_VISUAL_FAMILY;
use self::jobs::JOB_VISUAL_FAMILY;
use self::resources::RESOURCE_NODE_VISUAL_FAMILY;
use self::stashes::STARTER_STASH_VISUAL_FAMILY;
use self::structures::{BUILDING_VISUAL_FAMILY, CONSTRUCTION_SITE_VISUAL_FAMILY};

pub struct PresentationFamilyRuntimePlugin;

const FAMILY_VISUAL_REGISTRATIONS: [FamilyVisualRegistration; 8] = [
    CITIZEN_VISUAL_FAMILY,
    WILDLIFE_VISUAL_FAMILY,
    FIELD_VISUAL_FAMILY,
    JOB_VISUAL_FAMILY,
    BUILDING_VISUAL_FAMILY,
    CONSTRUCTION_SITE_VISUAL_FAMILY,
    STARTER_STASH_VISUAL_FAMILY,
    RESOURCE_NODE_VISUAL_FAMILY,
];

#[derive(Debug, Clone, Copy)]
pub struct FamilyVisualRegistration {
    pub definition: FamilyVisualDefinition,
    pub add_to_app: fn(&mut App, FamilyVisualDefinition),
    #[cfg(test)]
    pub add_to_schedule: fn(&mut Schedule, FamilyVisualDefinition),
}

#[derive(Resource, Debug, Clone)]
pub struct FamilyVisualRegistry {
    families: Vec<FamilyVisualDefinition>,
    lanes: PresentationDirty,
}

impl Default for FamilyVisualRegistry {
    fn default() -> Self {
        let families = FAMILY_VISUAL_REGISTRATIONS
            .into_iter()
            .map(|registration| registration.definition)
            .collect::<Vec<_>>();
        let lanes = families
            .iter()
            .fold(PresentationDirty::empty(), |lanes, family| {
                lanes | family.dirty_lane
            });
        Self { families, lanes }
    }
}

impl FamilyVisualRegistry {
    pub fn all_lanes(&self) -> PresentationDirty {
        self.lanes
    }

    pub fn families(&self) -> &[FamilyVisualDefinition] {
        &self.families
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FamilyVisualDefinition {
    pub dirty_lane: PresentationDirty,
    pub runtime: FamilyVisualRuntimeConfig,
    pub dirty_policy: FamilyVisualDirtyPolicy,
}

#[derive(Debug, Clone, Copy)]
pub struct FamilyVisualDirtyPolicy {
    pub query_changes: fn(&PresentationFamilySyncDirtyQueries) -> bool,
    pub resource_dependencies: FamilyVisualResourceDependencies,
    pub dependent_lanes: PresentationDirty,
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct FamilyVisualResourceDependencies: u16 {
        const ASSETS                = 1 << 0;
        const CONFIGS               = 1 << 1;
        const WILDLIFE_REGISTRY     = 1 << 2;
        const CONSTRUCTION_CATALOG  = 1 << 3;
        const RESOURCE_CATALOG      = 1 << 4;
        const NODE_CATALOG          = 1 << 5;
        const PRESENTATION_REGISTRY = 1 << 6;
        const CROP_CATALOG          = 1 << 7;
        const EXPLORATION_REVISIONS = 1 << 8;
        const EXPLORATION_DEBUG_VIEW = 1 << 9;
    }
}

impl Plugin for PresentationFamilyRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FamilyVisualRegistry>().add_systems(
            Update,
            refresh_presentation_family_sync_dirty
                .in_set(PresentationSyncPhaseSet::FamilyDirtyTracking),
        );
        for registration in FAMILY_VISUAL_REGISTRATIONS {
            (registration.add_to_app)(app, registration.definition);
        }
    }
}

#[cfg(test)]
pub fn configure_presentation_family_sync_schedule(schedule: &mut Schedule) {
    schedule.add_systems(
        refresh_presentation_family_sync_dirty
            .in_set(PresentationSyncPhaseSet::FamilyDirtyTracking),
    );
    for registration in FAMILY_VISUAL_REGISTRATIONS {
        (registration.add_to_schedule)(schedule, registration.definition);
    }
}

type ChangedCitizenVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Citizen>,
        Or<(
            Added<Citizen>,
            Changed<InsideBuilding>,
            Changed<LifeState>,
            Changed<CitizenPresentationState>,
            Changed<PhysicalPosition>,
            Changed<GridPosition>,
        )>,
    ),
>;

type ChangedWildlifeVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Wildlife>,
        Or<(
            Added<Wildlife>,
            Changed<InsideBuilding>,
            Changed<WildlifeSpeciesId>,
            Changed<LifeState>,
            Changed<LivingMaturityStage>,
            Changed<WalkerAnimationState>,
            Changed<PhysicalPosition>,
            Changed<GridPosition>,
        )>,
    ),
>;

type ChangedBuildingVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Building>,
        Or<(
            Added<Building>,
            Changed<GridPosition>,
            Changed<crate::gameplay::settlement::Building>,
            Changed<StructurePlaceholderProfile>,
        )>,
    ),
>;

type ChangedConstructionSiteVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<ConstructionSite>,
        Or<(
            Added<ConstructionSite>,
            Changed<GridPosition>,
            Changed<ConstructionTarget>,
            Changed<ConstructionMaterialRequirements>,
            Changed<Inventory>,
            Changed<RemainingConstructionWork>,
            Changed<ActiveBuilderLimit>,
            Changed<ActiveBuilders>,
            Changed<BelongsToSettlement>,
            Changed<StructurePlaceholderProfile>,
        )>,
    ),
>;

type ChangedStarterStashVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<StarterStash>,
        Or<(Added<StarterStash>, Changed<GridPosition>)>,
    ),
>;

type ChangedResourceNodeVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<ResourceNode>,
        Or<(
            Added<ResourceNode>,
            Changed<GridPosition>,
            Changed<ResourceNodeKind>,
            Changed<HarvestFacets>,
            Changed<ForestLifecycleStage>,
        )>,
    ),
>;

type ChangedFieldVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<crate::gameplay::farming::CultivatedField>,
        Or<(
            Added<crate::gameplay::farming::CultivatedField>,
            Changed<crate::gameplay::farming::FieldFootprint>,
            Changed<crate::gameplay::farming::FieldCrop>,
            Changed<crate::gameplay::farming::FieldCellStates>,
            Changed<crate::gameplay::farming::FieldLifecycleStage>,
            Changed<crate::gameplay::farming::FieldSeasonalWorkState>,
            Changed<crate::gameplay::farming::FieldHarvestState>,
        )>,
    ),
>;

type ChangedHarvestFacetVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<HarvestFacet>,
        Or<(Added<HarvestFacet>, Changed<ResourceNodeStock>)>,
    ),
>;

type ChangedJobVisualInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<SettlementJob>,
        Or<(
            Added<SettlementJob>,
            Changed<BelongsToSettlement>,
            Changed<JobKind>,
            Changed<JobLifecycle>,
            Changed<JobSource>,
            Changed<JobDestination>,
            Changed<ClaimedByWorker>,
            Changed<JobResourceAmount>,
            Changed<JobWorkAmount>,
            Changed<JobRecipe>,
            Changed<JobRecipeExecutionContext>,
        )>,
    ),
>;

type ChangedPublicStorageInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        Or<(With<StorageAccess>, With<PublicStorageCapacity>)>,
        Or<(
            Added<PublicStorageCapacity>,
            Changed<BelongsToSettlement>,
            Changed<StorageAccess>,
            Changed<PublicStorageCapacity>,
        )>,
    ),
>;

#[derive(SystemParam)]
pub struct PresentationFamilySyncDirtyQueries<'w, 's> {
    changed_citizens: ChangedCitizenVisualInputs<'w, 's>,
    changed_wildlife: ChangedWildlifeVisualInputs<'w, 's>,
    changed_buildings: ChangedBuildingVisualInputs<'w, 's>,
    changed_construction_sites: ChangedConstructionSiteVisualInputs<'w, 's>,
    changed_starter_stashes: ChangedStarterStashVisualInputs<'w, 's>,
    changed_resource_nodes: ChangedResourceNodeVisualInputs<'w, 's>,
    changed_fields: ChangedFieldVisualInputs<'w, 's>,
    changed_harvest_facets: ChangedHarvestFacetVisualInputs<'w, 's>,
    changed_jobs: ChangedJobVisualInputs<'w, 's>,
    changed_public_storages: ChangedPublicStorageInputs<'w, 's>,
}

#[derive(SystemParam)]
pub struct PresentationFamilySyncResources<'w> {
    assets: Res<'w, PlaceholderAssets>,
    configs: Option<Res<'w, PlaceholderConfigs>>,
    wildlife_registry: Option<Res<'w, WildlifeSpeciesRegistry>>,
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    resource_catalog: Option<Res<'w, ResourceCatalog>>,
    node_catalog: Option<Res<'w, NodeCatalog>>,
    presentation_registry: Option<Res<'w, ResourceNodePresentationRegistry>>,
    crop_catalog: Option<Res<'w, crate::gameplay::farming::CropCatalog>>,
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    exploration_mode: Option<Res<'w, crate::gameplay::world::ExplorationPresentationMode>>,
}

fn query_has_changes<T: bevy::ecs::query::QueryFilter>(query: &Query<Entity, T>) -> bool {
    !query.is_empty()
}

pub fn changed_citizen_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_citizens)
}

pub fn changed_wildlife_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_wildlife)
}

pub fn changed_building_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_buildings)
}

pub fn changed_construction_site_family_inputs(
    queries: &PresentationFamilySyncDirtyQueries,
) -> bool {
    query_has_changes(&queries.changed_construction_sites)
}

pub fn changed_starter_stash_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_starter_stashes)
}

pub fn changed_resource_node_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_resource_nodes)
        || query_has_changes(&queries.changed_harvest_facets)
}

pub fn changed_field_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_fields)
}

pub fn changed_job_family_inputs(queries: &PresentationFamilySyncDirtyQueries) -> bool {
    query_has_changes(&queries.changed_jobs) || query_has_changes(&queries.changed_public_storages)
}

#[derive(Debug, Clone, Copy, Default)]
struct PresentationFamilyResourceChanges {
    assets: bool,
    configs: bool,
    wildlife_registry: bool,
    construction_catalog: bool,
    resource_catalog: bool,
    node_catalog: bool,
    presentation_registry: bool,
    crop_catalog: bool,
    exploration_revisions: bool,
    exploration_debug_view: bool,
}

impl PresentationFamilySyncResources<'_> {
    fn changes(
        &self,
        exploration_tracker: &mut FamilyExplorationPresentationTracker,
    ) -> PresentationFamilyResourceChanges {
        let exploration_changes = exploration_tracker.capture(
            self.exploration.as_deref(),
            self.exploration_mode.as_deref(),
        );
        PresentationFamilyResourceChanges {
            assets: self.assets.is_changed(),
            configs: self.configs.as_ref().is_some_and(|res| res.is_changed()),
            wildlife_registry: self
                .wildlife_registry
                .as_ref()
                .is_some_and(|res| res.is_changed()),
            construction_catalog: self
                .construction_catalog
                .as_ref()
                .is_some_and(|res| res.is_changed()),
            resource_catalog: self
                .resource_catalog
                .as_ref()
                .is_some_and(|res| res.is_changed()),
            node_catalog: self
                .node_catalog
                .as_ref()
                .is_some_and(|res| res.is_changed()),
            presentation_registry: self
                .presentation_registry
                .as_ref()
                .is_some_and(|res| res.is_changed()),
            crop_catalog: self
                .crop_catalog
                .as_ref()
                .is_some_and(|res| res.is_changed()),
            exploration_revisions: exploration_changes.revisions_changed,
            exploration_debug_view: exploration_changes.mode_changed,
        }
    }
}

impl PresentationFamilyResourceChanges {
    fn matches(self, dependencies: FamilyVisualResourceDependencies) -> bool {
        (dependencies.contains(FamilyVisualResourceDependencies::ASSETS) && self.assets)
            || (dependencies.contains(FamilyVisualResourceDependencies::CONFIGS) && self.configs)
            || (dependencies.contains(FamilyVisualResourceDependencies::WILDLIFE_REGISTRY)
                && self.wildlife_registry)
            || (dependencies.contains(FamilyVisualResourceDependencies::CONSTRUCTION_CATALOG)
                && self.construction_catalog)
            || (dependencies.contains(FamilyVisualResourceDependencies::RESOURCE_CATALOG)
                && self.resource_catalog)
            || (dependencies.contains(FamilyVisualResourceDependencies::NODE_CATALOG)
                && self.node_catalog)
            || (dependencies.contains(FamilyVisualResourceDependencies::PRESENTATION_REGISTRY)
                && self.presentation_registry)
            || (dependencies.contains(FamilyVisualResourceDependencies::CROP_CATALOG)
                && self.crop_catalog)
            || (dependencies.contains(FamilyVisualResourceDependencies::EXPLORATION_REVISIONS)
                && self.exploration_revisions)
            || (dependencies.contains(FamilyVisualResourceDependencies::EXPLORATION_DEBUG_VIEW)
                && self.exploration_debug_view)
    }
}

pub fn refresh_presentation_family_sync_dirty(
    registry: Res<FamilyVisualRegistry>,
    resources: PresentationFamilySyncResources,
    mut exploration_tracker: ResMut<FamilyExplorationPresentationTracker>,
    queries: PresentationFamilySyncDirtyQueries,
    mut removal_dirty: ResMut<PresentationRemovalDirty>,
    mut dirty: ResMut<PresentationDirty>,
) {
    dirty.remove(registry.all_lanes());

    let removed_lanes = removal_dirty.take(registry.all_lanes());
    let resource_changes = resources.changes(&mut exploration_tracker);

    let mut lanes = PresentationDirty::empty();
    for family in registry.families() {
        let policy = family.dirty_policy;
        let is_dirty = (policy.query_changes)(&queries)
            || removed_lanes.contains(family.dirty_lane)
            || resource_changes.matches(policy.resource_dependencies)
            || lanes.intersects(policy.dependent_lanes);
        if is_dirty {
            lanes.insert(family.dirty_lane);
        }
    }
    dirty.insert(lanes);
}

#[derive(Debug, Clone, Copy)]
pub struct FamilyVisualRuntimeConfig {
    pub label_prefix: &'static str,
    pub selection_priority: WorldSelectionPriority,
}

pub fn family_lane_dirty(lane: PresentationDirty, dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(lane)
}

pub(super) fn apply_debug_ghost_material(
    spec: &mut PlaceholderVisualSpec,
    material: Handle<StandardMaterial>,
) {
    spec.material = material.clone();
    for piece in &mut spec.pieces {
        piece.material = material.clone();
    }
}

pub fn sync_mesh_family_visuals<T: Component, Queries, SpecFn, PickFn>(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    entities: &Query<Entity, With<T>>,
    queries: &Queries,
    runtime: FamilyVisualRuntimeConfig,
    spec_for_entity: SpecFn,
    pick_volume_for_entity: PickFn,
) where
    SpecFn: Fn(&Queries, Entity) -> Option<PlaceholderVisualSpec>,
    PickFn: Fn(&Queries, Entity) -> Option<PickVolumeTarget>,
{
    for entity in entities.iter() {
        let Some(spec) = spec_for_entity(queries, entity) else {
            commands.entity(entity).insert(Visibility::Hidden);
            continue;
        };
        sync_mesh_owner_visual(
            commands,
            pieces_query,
            entity,
            runtime,
            spec,
            pick_volume_for_entity(queries, entity),
        );
    }
}

pub fn sync_landmark_family_visuals<T: Component, Queries, SpecFn>(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    entities: &Query<Entity, With<T>>,
    queries: &Queries,
    runtime: FamilyVisualRuntimeConfig,
    pick_volume: Option<PickVolumeTarget>,
    spec_for_entity: SpecFn,
) where
    SpecFn: Fn(&Queries, Entity) -> Option<PlaceholderVisualSpec>,
{
    for entity in entities.iter() {
        let Some(spec) = spec_for_entity(queries, entity) else {
            commands.entity(entity).insert(Visibility::Hidden);
            continue;
        };
        sync_landmark_owner_visual(commands, pieces_query, entity, runtime, spec, pick_volume);
    }
}

pub fn pick_volume_target_from_metadata(
    metadata: PresentationInteractionMetadata,
) -> Option<PickVolumeTarget> {
    metadata.pick_volume.map(|pick_volume| PickVolumeTarget {
        elevation: pick_volume.elevation,
        padding: pick_volume.padding,
        priority: metadata.selection_priority,
    })
}

trait QueryDescriptorExtractor<'w, 's, Q: QueryData> {
    fn extract_descriptor<F, Out>(&self, entity: Entity, extract: F) -> Option<Out>
    where
        for<'a, 'b> F:
            FnOnce(<<Q as QueryData>::ReadOnly as QueryData>::Item<'a, 'b>) -> Option<Out>;
}

impl<'w, 's, Q: QueryData> QueryDescriptorExtractor<'w, 's, Q> for Query<'w, 's, Q> {
    fn extract_descriptor<F, Out>(&self, entity: Entity, extract: F) -> Option<Out>
    where
        for<'a, 'b> F:
            FnOnce(<<Q as QueryData>::ReadOnly as QueryData>::Item<'a, 'b>) -> Option<Out>,
    {
        self.get(entity).ok().and_then(extract)
    }
}

trait MapDescriptorExtractor<T> {
    fn extract_descriptor<F, Out>(&self, entity: Entity, extract: F) -> Option<Out>
    where
        F: FnOnce(T) -> Option<Out>;
}

impl<T: Copy> MapDescriptorExtractor<T> for HashMap<Entity, T> {
    fn extract_descriptor<F, Out>(&self, entity: Entity, extract: F) -> Option<Out>
    where
        F: FnOnce(T) -> Option<Out>,
    {
        self.get(&entity).copied().and_then(extract)
    }
}

fn sync_landmark_owner_visual(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    entity: Entity,
    config: FamilyVisualRuntimeConfig,
    spec: PlaceholderVisualSpec,
    pick_volume: Option<PickVolumeTarget>,
) {
    let mut cl = commands.entity(entity);
    cl.insert((spec.transform, Visibility::Visible));
    if let Some(vol) = pick_volume {
        cl.insert(vol);
    }

    sync_landmark_visual_pieces(
        commands,
        pieces_query,
        entity,
        VisualPieceSyncOptions {
            label_prefix: config.label_prefix,
            selection_target: Some(selection_target(entity, config.selection_priority)),
        },
        LandmarkVisualPieceSpec {
            label: spec.root_label,
            mesh: spec.mesh,
            material: spec.material,
            transform: spec.transform,
        },
        persistent_landmark_visual_piece_specs(spec.pieces),
    )
}

fn sync_mesh_owner_visual(
    commands: &mut Commands,
    pieces_query: &Query<(Entity, &LandmarkVisualPiece)>,
    entity: Entity,
    config: FamilyVisualRuntimeConfig,
    spec: PlaceholderVisualSpec,
    pick_volume: Option<PickVolumeTarget>,
) {
    let selection_target = selection_target(entity, config.selection_priority);
    let transform = spec.transform;
    let pieces = spec.pieces;

    let mut cl = commands.entity(entity);
    cl.insert((
        Mesh3d(spec.mesh),
        MeshMaterial3d(spec.material),
        transform,
        Visibility::Visible,
        selection_target,
        selection_pickable(selection_target.priority),
    ));
    if let Some(vol) = pick_volume {
        cl.insert(vol);
    }
    sync_secondary_visual_pieces(
        commands,
        pieces_query,
        entity,
        VisualPieceSyncOptions {
            label_prefix: config.label_prefix,
            selection_target: Some(selection_target),
        },
        pieces,
    );
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::presentation::placeholder::placeholder_test_world;
    use crate::gameplay::presentation::runtime::invalidation::{
        PresentationRemovalDirty, register_presentation_invalidation_observers_for_test,
    };

    type RefreshSystemState<'w, 's> = SystemState<(
        Res<'w, FamilyVisualRegistry>,
        PresentationFamilySyncResources<'w>,
        ResMut<'w, FamilyExplorationPresentationTracker>,
        PresentationFamilySyncDirtyQueries<'w, 's>,
        ResMut<'w, PresentationRemovalDirty>,
        ResMut<'w, PresentationDirty>,
    )>;

    fn insert_refresh_resources(world: &mut World) {
        world.insert_resource(PresentationDirty::default());
        world.insert_resource(PresentationRemovalDirty::default());
        world.insert_resource(FamilyVisualRegistry::default());
        world.insert_resource(FamilyExplorationPresentationTracker::default());
        world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::Normal);
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 8));
        exploration.set_cell_discovered(GridPosition::new(1, 1));
        world.insert_resource(exploration);
        register_presentation_invalidation_observers_for_test(world);
    }

    fn run_refresh(world: &mut World, state: &mut RefreshSystemState<'_, '_>) {
        let (registry, resources, exploration_tracker, queries, removal_dirty, dirty) =
            state.get_mut(world);

        refresh_presentation_family_sync_dirty(
            registry,
            resources,
            exploration_tracker,
            queries,
            removal_dirty,
            dirty,
        );
        state.apply(world);
    }

    #[test]
    fn presentation_family_dirty_skips_steady_state_frames_after_priming() {
        let mut world = placeholder_test_world(false);
        insert_refresh_resources(&mut world);
        let mut state = RefreshSystemState::new(&mut world);
        world.spawn((
            Citizen,
            LifeState::Alive,
            PhysicalPosition(Vec2::new(1.0, 2.0)),
            CitizenPresentationState::default(),
        ));

        run_refresh(&mut world, &mut state);
        world.clear_trackers();

        run_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::default()
        );
    }

    #[test]
    fn removing_job_entity_marks_job_and_dependent_construction_lanes() {
        let mut world = placeholder_test_world(false);
        insert_refresh_resources(&mut world);
        let mut state = RefreshSystemState::new(&mut world);
        let settlement = world.spawn_empty().id();
        let job = world
            .spawn((
                SettlementJob,
                BelongsToSettlement(settlement),
                JobKind::Harvest,
                JobLifecycle::Open,
            ))
            .id();

        run_refresh(&mut world, &mut state);
        world.clear_trackers();

        world.entity_mut(job).despawn();

        run_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::JOB_VISUALS | PresentationDirty::CONSTRUCTION_SITE_VISUALS
        );
    }

    #[test]
    fn citizen_motion_change_marks_only_the_citizen_family_lane() {
        let mut world = placeholder_test_world(false);
        insert_refresh_resources(&mut world);
        let mut state = RefreshSystemState::new(&mut world);
        let citizen = world
            .spawn((
                Citizen,
                LifeState::Alive,
                PhysicalPosition(Vec2::new(1.0, 2.0)),
                CitizenPresentationState::default(),
            ))
            .id();

        run_refresh(&mut world, &mut state);
        world.clear_trackers();

        world
            .entity_mut(citizen)
            .insert(PhysicalPosition(Vec2::new(2.0, 2.0)));

        run_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::CITIZEN_VISUALS
        );
    }

    #[test]
    fn removing_physical_position_marks_actor_family_lanes() {
        let mut world = placeholder_test_world(false);
        insert_refresh_resources(&mut world);
        let mut state = RefreshSystemState::new(&mut world);
        let citizen = world
            .spawn((
                Citizen,
                LifeState::Alive,
                PhysicalPosition(Vec2::new(1.0, 2.0)),
                CitizenPresentationState::default(),
            ))
            .id();

        run_refresh(&mut world, &mut state);
        world.clear_trackers();
        world.insert_resource(PresentationDirty::default());

        world.entity_mut(citizen).remove::<PhysicalPosition>();

        run_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::CITIZEN_VISUALS | PresentationDirty::WILDLIFE_VISUALS
        );
    }

    #[test]
    fn exploration_revision_changes_mark_resource_and_wildlife_lanes() {
        let mut world = placeholder_test_world(false);
        insert_refresh_resources(&mut world);
        let mut state = RefreshSystemState::new(&mut world);

        run_refresh(&mut world, &mut state);
        world.clear_trackers();
        world.insert_resource(PresentationDirty::default());

        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_visible(GridPosition::new(2, 2));
        run_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::RESOURCE_NODE_VISUALS | PresentationDirty::WILDLIFE_VISUALS
        );
    }

    #[test]
    fn debug_view_toggle_marks_resource_and_wildlife_lanes() {
        let mut world = placeholder_test_world(false);
        insert_refresh_resources(&mut world);
        let mut state = RefreshSystemState::new(&mut world);

        run_refresh(&mut world, &mut state);
        world.clear_trackers();
        world.insert_resource(PresentationDirty::default());

        world
            .resource_mut::<crate::gameplay::world::ExplorationPresentationMode>()
            .toggle();
        run_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::RESOURCE_NODE_VISUALS | PresentationDirty::WILDLIFE_VISUALS
        );
    }
}
