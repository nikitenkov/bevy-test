pub mod animation;
pub mod blend;
mod dirty;
mod families;
pub mod helpers;
mod invalidation;
mod selection;
mod terrain;

use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector,
};
use crate::prelude::*;

use self::dirty::{
    PresentationDirty, SelectionExplorationPresentationTracker,
    TerrainExplorationPresentationTracker, reset_presentation_dirty,
};
use self::families::PresentationFamilyRuntimePlugin;
#[cfg(test)]
use self::families::configure_presentation_family_sync_schedule;
use self::helpers::{
    OverlayVisualDescriptor, VisualPieceSyncOptions, apply_overlay_visual,
    persistent_landmark_visual_piece_specs, selection_pick_volume_pickable, selection_pickable,
    selection_target, sync_landmark_visual_pieces, sync_secondary_visual_pieces,
};
use self::invalidation::{PresentationRemovalDirty, register_presentation_invalidation_observers};
use self::selection::{
    SelectionPresentationState, build_preview_visibility_dirty, build_preview_visual_dirty,
    ensure_helper_visuals, field_preview_visibility_dirty, field_preview_visual_dirty,
    hide_build_preview_visual, hide_field_preview_visual, refresh_selection_presentation_dirty,
    should_sync_selection_marker, should_sync_selection_pick_volumes, sync_build_preview_visual,
    sync_field_preview_visual, sync_selection_marker, sync_selection_pick_volumes,
};

pub struct PresentationRuntimePlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PresentationSyncSet;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PresentationAnimationSet {
    /// Reset the shared dirty lanes before any invalidation refreshers run.
    ResetDirty,
    /// Refresh dirty animation inputs after UI interaction mutations land.
    DirtyTracking,
    /// Apply animation state changes before any visual sync reads them.
    StateSync,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PresentationSyncPhaseSet {
    /// Ensure shared helper entities exist before later phases update them.
    Helpers,
    /// Rebuild authored terrain inputs before terrain meshes consume them.
    TerrainDescriptor,
    /// Sync terrain mesh and piece visuals.
    TerrainVisuals,
    /// Refresh family dirty flags before family sync systems run.
    FamilyDirtyTracking,
    /// Sync family-owned visuals that depend on placeholder assets and animation state.
    FamilyVisuals,
    /// Update selection helpers and build previews last so they see final world state.
    Selection,
}

struct PresentationInitializationPlugin;
struct PresentationAnimationPlugin;
struct PresentationTerrainPlugin;
struct PresentationSelectionPlugin;

const PRESENTATION_TERRAIN_METRIC_GROUP: &str = "PresentationTerrain";

fn record_presentation_terrain_counter(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
    amount: u64,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(PRESENTATION_TERRAIN_METRIC_GROUP, counter, amount);
    }
}

fn configure_presentation_runtime_sets(app: &mut App) {
    app.configure_sets(
        Update,
        PresentationSyncSet.run_if(resource_exists::<PlaceholderAssets>),
    );

    app.configure_sets(
        Update,
        (
            PresentationAnimationSet::ResetDirty,
            PresentationAnimationSet::DirtyTracking,
            PresentationAnimationSet::StateSync,
        )
            .chain()
            .after(crate::gameplay::ui::UiPhaseSet::Interactions)
            .before(PresentationSyncSet)
            .before(crate::gameplay::ui::UiPhaseSet::ProjectionRefresh)
            .in_set(crate::gameplay::GameplayFrameSet::Presentation),
    );

    app.configure_sets(
        Update,
        (
            PresentationSyncPhaseSet::Helpers,
            PresentationSyncPhaseSet::TerrainDescriptor,
            PresentationSyncPhaseSet::TerrainVisuals,
            PresentationSyncPhaseSet::FamilyDirtyTracking,
            PresentationSyncPhaseSet::FamilyVisuals,
            PresentationSyncPhaseSet::Selection,
        )
            .chain()
            .in_set(PresentationSyncSet),
    );
}

impl Plugin for PresentationRuntimePlugin {
    fn build(&self, app: &mut App) {
        configure_presentation_runtime_sets(app);
        app.init_resource::<PresentationDirty>()
            .init_resource::<PresentationRemovalDirty>()
            .init_resource::<TerrainExplorationPresentationTracker>()
            .init_resource::<self::dirty::FamilyExplorationPresentationTracker>()
            .init_resource::<SelectionExplorationPresentationTracker>();
        register_presentation_invalidation_observers(app);
        app.add_plugins((
            PresentationInitializationPlugin,
            PresentationAnimationPlugin,
            PresentationTerrainPlugin,
            PresentationFamilyRuntimePlugin,
            PresentationSelectionPlugin,
        ));
    }
}

impl Plugin for PresentationInitializationPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(animation::on_insert_citizen_intention)
            .add_observer(
                crate::gameplay::presentation::placeholder::apply_structure_placeholder_profile_from_building,
            )
            .add_observer(
                crate::gameplay::presentation::placeholder::apply_site_placeholder_profile,
            )
            .add_systems(
                Update,
                crate::gameplay::presentation::placeholder::backfill_structure_placeholder_profiles
                    .run_if(resource_exists::<ConstructionCatalog>)
                    .in_set(PresentationSyncSet),
            )
            .add_systems(
                Update,
                crate::gameplay::presentation::placeholder::initialize_placeholder_assets
                    .in_set(crate::gameplay::ui::UiPhaseSet::Interactions),
            );
    }
}

impl Plugin for PresentationAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            reset_presentation_dirty.in_set(PresentationAnimationSet::ResetDirty),
        )
        .add_systems(
            Update,
            animation::refresh_animation_sync_dirty.in_set(PresentationAnimationSet::DirtyTracking),
        )
        .add_systems(
            Update,
            (
                animation::timed_sync_walker_animation_states
                    .run_if(animation::should_sync_walker_animation_states),
                animation::timed_sync_citizen_animation_states
                    .run_if(animation::should_sync_citizen_animation_states),
                animation::timed_sync_citizen_presentation_states
                    .run_if(animation::should_sync_citizen_presentation_states),
            )
                .chain()
                .in_set(PresentationAnimationSet::StateSync),
        );
    }
}

impl Plugin for PresentationTerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            refresh_presentation_terrain_dirty.in_set(PresentationSyncPhaseSet::TerrainDescriptor),
        )
        .add_systems(
            Update,
            sync_presentation_terrain
                .run_if(should_sync_presentation_terrain)
                .after(refresh_presentation_terrain_dirty)
                .in_set(PresentationSyncPhaseSet::TerrainDescriptor),
        )
        .add_systems(
            Update,
            (
                terrain::sync_ground_visual.run_if(should_sync_ground_visual),
                terrain::sync_starter_clearing_visuals.run_if(should_sync_starter_clearing_visuals),
                terrain::sync_terrain_visuals.run_if(should_sync_terrain_visuals),
            )
                .chain()
                .in_set(PresentationSyncPhaseSet::TerrainVisuals),
        );
    }
}

impl Plugin for PresentationSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelectionPresentationState>()
            .add_systems(
                Update,
                ensure_helper_visuals.in_set(PresentationSyncPhaseSet::Helpers),
            )
            .add_systems(
                Update,
                (
                    refresh_selection_presentation_dirty,
                    sync_selection_pick_volumes.run_if(should_sync_selection_pick_volumes),
                    sync_selection_marker.run_if(should_sync_selection_marker),
                    hide_build_preview_visual
                        .run_if(build_placement_inactive)
                        .run_if(build_preview_visibility_dirty),
                    sync_build_preview_visual
                        .run_if(build_placement_active)
                        .run_if(build_preview_visual_dirty),
                    hide_field_preview_visual
                        .run_if(field_designation_inactive)
                        .run_if(field_preview_visibility_dirty),
                    sync_field_preview_visual
                        .run_if(field_designation_active)
                        .run_if(field_preview_visual_dirty),
                )
                    .chain()
                    .in_set(PresentationSyncPhaseSet::Selection),
            );
    }
}
use super::placeholder::{
    LandmarkVisualPieceSpec, PlaceholderAssets, PlaceholderConfigs, ResourceNodeVisualSummary,
    terrain_feature_visual_piece_specs,
};
use super::support::{footprint_center, grid_to_vec2, u32_to_f32};
use crate::gameplay::ai::PhysicalPosition;
use crate::gameplay::construction::prelude::{ConstructionCatalog, ConstructionTarget};
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, Citizen, ConstructionSite, StarterStash,
};
use crate::gameplay::ui::{
    BuildPlacementState, FieldDesignationState, UiState, build_placement_active,
    build_placement_inactive, field_designation_active, field_designation_inactive,
};
use crate::gameplay::world::{
    GridPosition, GridRect, MapDimensions, ResourceNode, StarterClearing, TerrainKind,
    TerrainRegistry, TerrainSurfaceDescriptor, Wildlife, WildlifeSpeciesId,
    WildlifeSpeciesRegistry, WorldMap,
};

#[derive(Component)]
pub struct GroundVisual;

#[derive(Component)]
pub struct SelectionMarker;

#[derive(Component)]
pub struct BuildPreviewMarker;

#[derive(Component)]
pub struct FieldDesignationPreviewMarker;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum WorldSelectionPriority {
    Citizen = 0,
    ConstructionSite = 1,
    Building = 2,
    ResourceNode = 3,
    Job = 4,
    Field = 5,
}

impl WorldSelectionPriority {
    pub const fn rank(self) -> u8 {
        self as u8
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldSelectionPickTarget {
    pub target: Entity,
    pub priority: WorldSelectionPriority,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldSelectionPickVolume {
    pub owner: Entity,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LandmarkVisualPiece {
    pub owner: Entity,
    pub slot: u8,
}

type ChangedWorldMapInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<WorldMap>,
        Or<(
            Added<WorldMap>,
            Added<MapDimensions>,
            Changed<MapDimensions>,
        )>,
    ),
>;

type ChangedStarterClearingInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<StarterClearing>,
        Or<(Added<StarterClearing>, Added<GridRect>, Changed<GridRect>)>,
    ),
>;

type ChangedTerrainFeatureInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<TerrainKind>,
        Or<(
            Added<TerrainKind>,
            Changed<TerrainKind>,
            Added<GridRect>,
            Changed<GridRect>,
        )>,
    ),
>;

#[derive(SystemParam)]
struct PresentationTerrainDirtyQueries<'w, 's> {
    maps: Query<'w, 's, Entity, With<WorldMap>>,
    terrain_features: Query<'w, 's, Entity, With<TerrainKind>>,
    changed_maps: ChangedWorldMapInputs<'w, 's>,
    changed_starter_clearings: ChangedStarterClearingInputs<'w, 's>,
    changed_terrain_features: ChangedTerrainFeatureInputs<'w, 's>,
}

#[derive(SystemParam)]
struct TerrainExplorationDirtyInputs<'w> {
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    exploration_mode: Option<Res<'w, crate::gameplay::world::ExplorationPresentationMode>>,
    tracker: ResMut<'w, TerrainExplorationPresentationTracker>,
}

impl TerrainExplorationDirtyInputs<'_> {
    fn changed(&mut self) -> bool {
        self.tracker
            .capture(
                self.exploration.as_deref(),
                self.exploration_mode.as_deref(),
            )
            .any()
    }
}

fn refresh_presentation_terrain_dirty(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    terrain_registry: Res<TerrainRegistry>,
    surface: Option<Res<TerrainSurfaceDescriptor>>,
    queries: PresentationTerrainDirtyQueries,
    mut exploration: TerrainExplorationDirtyInputs,
    mut removal_dirty: ResMut<PresentationRemovalDirty>,
    mut dirty: ResMut<PresentationDirty>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        PRESENTATION_TERRAIN_METRIC_GROUP,
        "refresh_presentation_terrain_dirty",
    );
    record_presentation_terrain_counter(perf_collector, "dirty_refresh_runs_total", 1);
    dirty.remove(PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES);

    let exploration_changed = exploration.changed();
    let removed_lanes = removal_dirty
        .take(PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES);
    let surface_dirty = terrain_registry.is_changed()
        || !queries.changed_maps.is_empty()
        || !queries.changed_starter_clearings.is_empty()
        || !queries.changed_terrain_features.is_empty()
        || exploration_changed
        || removed_lanes.contains(PresentationDirty::TERRAIN_SURFACE)
        || (surface.is_none() && !queries.maps.is_empty());
    let terrain_features_dirty = terrain_registry.is_changed()
        || !queries.changed_terrain_features.is_empty()
        || exploration_changed
        || removed_lanes.contains(PresentationDirty::TERRAIN_FEATURES)
        || (surface.is_none() && !queries.terrain_features.is_empty());

    if exploration_changed {
        record_presentation_terrain_counter(perf_collector, "exploration_dirty_total", 1);
    }

    if surface_dirty {
        dirty.insert(PresentationDirty::TERRAIN_SURFACE);
        record_presentation_terrain_counter(perf_collector, "terrain_surface_dirty_total", 1);
    }
    if terrain_features_dirty {
        dirty.insert(PresentationDirty::TERRAIN_FEATURES);
        record_presentation_terrain_counter(perf_collector, "terrain_feature_dirty_total", 1);
    }
    if !surface_dirty && !terrain_features_dirty {
        record_presentation_terrain_counter(perf_collector, "steady_state_clean_runs_total", 1);
    }
}

fn should_sync_presentation_terrain(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::TERRAIN_SURFACE)
}

fn should_sync_ground_visual(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::TERRAIN_SURFACE)
}

fn should_sync_starter_clearing_visuals(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::TERRAIN_SURFACE)
}

fn should_sync_terrain_visuals(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::TERRAIN_FEATURES)
}

fn sync_presentation_terrain(
    mut commands: Commands,
    map_query: Query<&MapDimensions, With<WorldMap>>,
    clearing_query: Query<&GridRect, With<StarterClearing>>,
    terrain_query: Query<(&TerrainKind, &GridRect)>,
    terrain_registry: Res<TerrainRegistry>,
    surface: Option<Res<TerrainSurfaceDescriptor>>,
) {
    let Some(surface_descriptor) = terrain_surface_descriptor_from_query(
        &map_query,
        &clearing_query,
        &terrain_query,
        &terrain_registry,
    ) else {
        return;
    };

    if surface
        .as_deref()
        .is_none_or(|existing| *existing != surface_descriptor)
    {
        commands.insert_resource(surface_descriptor);
    }
}

#[cfg(test)]
pub fn run_all_presentation_sync(world: &mut World) {
    if !world.contains_resource::<PresentationRuntimeSyncSchedule>() {
        world.init_resource::<PresentationRuntimeSyncSchedule>();
    }

    let mut schedule = world
        .remove_resource::<PresentationRuntimeSyncSchedule>()
        .expect("presentation runtime sync schedule should be initialized");
    schedule.0.run(world);
    world.insert_resource(schedule);
}

#[cfg(test)]
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct PresentationTestAnimationSet;

#[cfg(test)]
#[derive(Resource)]
struct PresentationRuntimeSyncSchedule(Schedule);

#[cfg(test)]
impl Default for PresentationRuntimeSyncSchedule {
    fn default() -> Self {
        let mut schedule = Schedule::default();
        schedule.configure_sets(
            (
                PresentationTestAnimationSet,
                PresentationAnimationSet::ResetDirty,
                PresentationSyncPhaseSet::Helpers,
                PresentationSyncPhaseSet::TerrainDescriptor,
                PresentationSyncPhaseSet::TerrainVisuals,
                PresentationSyncPhaseSet::FamilyDirtyTracking,
                PresentationSyncPhaseSet::FamilyVisuals,
                PresentationSyncPhaseSet::Selection,
            )
                .chain(),
        );
        schedule.add_systems(
            animation::sync_citizen_presentation_states.in_set(PresentationTestAnimationSet),
        );
        schedule.add_systems(reset_presentation_dirty.in_set(PresentationAnimationSet::ResetDirty));
        schedule.add_systems(ensure_helper_visuals.in_set(PresentationSyncPhaseSet::Helpers));
        schedule.add_systems(
            refresh_presentation_terrain_dirty.in_set(PresentationSyncPhaseSet::TerrainDescriptor),
        );
        schedule.add_systems(
            sync_presentation_terrain
                .run_if(should_sync_presentation_terrain)
                .after(refresh_presentation_terrain_dirty)
                .in_set(PresentationSyncPhaseSet::TerrainDescriptor),
        );
        schedule.add_systems(
            (
                terrain::sync_ground_visual.run_if(should_sync_ground_visual),
                terrain::sync_starter_clearing_visuals.run_if(should_sync_starter_clearing_visuals),
                terrain::sync_terrain_visuals.run_if(should_sync_terrain_visuals),
            )
                .chain()
                .in_set(PresentationSyncPhaseSet::TerrainVisuals),
        );
        configure_presentation_family_sync_schedule(&mut schedule);
        schedule.add_systems(
            (
                refresh_selection_presentation_dirty,
                sync_selection_pick_volumes.run_if(should_sync_selection_pick_volumes),
                sync_selection_marker.run_if(should_sync_selection_marker),
                hide_build_preview_visual
                    .run_if(build_placement_inactive)
                    .run_if(build_preview_visibility_dirty),
                sync_build_preview_visual
                    .run_if(build_placement_active)
                    .run_if(build_preview_visual_dirty),
            )
                .chain()
                .in_set(PresentationSyncPhaseSet::Selection),
        );
        Self(schedule)
    }
}

#[cfg(test)]
pub fn terrain_surface_descriptor_from_world(
    world: &mut World,
) -> Option<TerrainSurfaceDescriptor> {
    let terrain_registry = world.resource::<TerrainRegistry>().clone();
    let dimensions = world
        .query_filtered::<&MapDimensions, With<WorldMap>>()
        .iter(world)
        .next()
        .copied()?;
    let starter_clearing = world
        .query_filtered::<&GridRect, With<StarterClearing>>()
        .iter(world)
        .next()
        .copied();
    let terrain_features = world
        .query::<(&TerrainKind, &GridRect)>()
        .iter(world)
        .map(|(kind, rect)| (*kind, *rect))
        .collect::<Vec<_>>();

    Some(TerrainSurfaceDescriptor::from_authored_regions(
        dimensions,
        starter_clearing,
        &terrain_features,
        &terrain_registry,
    ))
}

fn terrain_surface_descriptor_from_query(
    map_query: &Query<&MapDimensions, With<WorldMap>>,
    clearing_query: &Query<&GridRect, With<StarterClearing>>,
    terrain_query: &Query<(&TerrainKind, &GridRect)>,
    terrain_registry: &TerrainRegistry,
) -> Option<TerrainSurfaceDescriptor> {
    let dimensions = map_query.iter().next().copied()?;
    let starter_clearing = clearing_query.iter().next().copied();
    let terrain_features = terrain_query
        .iter()
        .map(|(kind, rect)| (*kind, *rect))
        .collect::<Vec<_>>();

    Some(TerrainSurfaceDescriptor::from_authored_regions(
        dimensions,
        starter_clearing,
        &terrain_features,
        terrain_registry,
    ))
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::presentation::runtime::invalidation::{
        PresentationRemovalDirty, register_presentation_invalidation_observers_for_test,
    };

    type TerrainRefreshSystemState<'w, 's> = SystemState<(
        Option<Res<'w, AppPerformanceCollector>>,
        Res<'w, TerrainRegistry>,
        Option<Res<'w, TerrainSurfaceDescriptor>>,
        PresentationTerrainDirtyQueries<'w, 's>,
        TerrainExplorationDirtyInputs<'w>,
        ResMut<'w, PresentationRemovalDirty>,
        ResMut<'w, PresentationDirty>,
    )>;

    fn terrain_dirty_test_world() -> (World, Entity, Entity) {
        let mut world = World::new();
        let terrain_registry = TerrainRegistry::shared().clone();
        world.insert_resource(terrain_registry.clone());
        world.insert_resource(PresentationDirty::default());
        world.insert_resource(PresentationRemovalDirty::default());
        world.insert_resource(TerrainExplorationPresentationTracker::default());
        world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::Normal);
        register_presentation_invalidation_observers_for_test(&mut world);

        world.spawn((WorldMap, MapDimensions::new(8, 6, 1)));
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 6));
        exploration.set_cell_discovered(GridPosition::new(1, 1));
        world.insert_resource(exploration);
        let clearing = world
            .spawn((StarterClearing, GridRect::new(1, 1, 2, 2)))
            .id();
        let terrain_feature = world
            .spawn((terrain_registry.stone_outcrop(), GridRect::new(4, 2, 2, 2)))
            .id();
        let surface = terrain_surface_descriptor_from_world(&mut world)
            .expect("terrain test world should produce a surface descriptor");
        world.insert_resource(surface);

        (world, clearing, terrain_feature)
    }

    fn run_terrain_refresh(world: &mut World, state: &mut TerrainRefreshSystemState<'_, '_>) {
        let (perf_collector, terrain_registry, surface, queries, exploration, removal_dirty, dirty) =
            state.get_mut(world);
        refresh_presentation_terrain_dirty(
            perf_collector,
            terrain_registry,
            surface,
            queries,
            exploration,
            removal_dirty,
            dirty,
        );
        state.apply(world);
    }

    fn prime_terrain_dirty_state(world: &mut World, state: &mut TerrainRefreshSystemState<'_, '_>) {
        run_terrain_refresh(world, state);
        world.clear_trackers();
        world.insert_resource(PresentationDirty::default());
    }

    #[test]
    fn terrain_sync_dirty_skips_steady_state_frames_after_priming() {
        let (mut world, _, _) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::default()
        );
    }

    #[test]
    fn unrelated_grid_rect_changes_do_not_mark_terrain_dirty() {
        let (mut world, _, _) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        world.spawn(GridRect::new(0, 0, 1, 1));
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::default()
        );
    }

    #[test]
    fn starter_clearing_changes_only_mark_surface_lane() {
        let (mut world, clearing, _) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        world.entity_mut(clearing).insert(GridRect::new(1, 1, 3, 3));
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::TERRAIN_SURFACE
        );
    }

    #[test]
    fn terrain_feature_changes_mark_surface_and_feature_lanes() {
        let (mut world, _, terrain_feature) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        world
            .entity_mut(terrain_feature)
            .insert(GridRect::new(4, 2, 3, 2));
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES
        );
    }

    #[test]
    fn terrain_feature_grid_rect_removals_mark_surface_and_feature_lanes() {
        let (mut world, _, terrain_feature) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        world.entity_mut(terrain_feature).remove::<GridRect>();
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES
        );
    }

    #[test]
    fn exploration_revision_changes_mark_surface_and_feature_lanes() {
        let (mut world, _, _) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_visible(GridPosition::new(2, 2));
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES
        );
    }

    #[test]
    fn debug_view_toggle_marks_surface_and_feature_lanes() {
        let (mut world, _, _) = terrain_dirty_test_world();
        let mut state = TerrainRefreshSystemState::new(&mut world);

        prime_terrain_dirty_state(&mut world, &mut state);
        world
            .resource_mut::<crate::gameplay::world::ExplorationPresentationMode>()
            .toggle();
        run_terrain_refresh(&mut world, &mut state);

        assert_eq!(
            *world.resource::<PresentationDirty>(),
            PresentationDirty::TERRAIN_SURFACE | PresentationDirty::TERRAIN_FEATURES
        );
    }
}
