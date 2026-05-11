use crate::gameplay::{GameplaySimulationSet, settlement};
use crate::prelude::*;

use super::super::map::{GridPosition, NavigationGrid, WorldMap};
use super::DynamicBlocker;

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedDynamicNavigationBlocker {
    kind: DynamicBlocker,
    cells: Vec<GridPosition>,
}

#[derive(Debug, Default, Resource)]
struct NavigationDynamicBlockerState {
    initialized: bool,
    applied: HashMap<Entity, AppliedDynamicNavigationBlocker>,
}

#[derive(Debug, Default, Resource)]
struct RemovedDynamicNavigationBlockers {
    entities: HashSet<Entity>,
}

impl RemovedDynamicNavigationBlockers {
    fn mark(&mut self, entity: Entity) {
        self.entities.insert(entity);
    }

    fn take(&mut self) -> HashSet<Entity> {
        std::mem::take(&mut self.entities)
    }

    fn clear(&mut self) {
        self.entities.clear();
    }
}

/// Marks entities whose dynamic blocker has already been applied outside the
/// fixed-step sync, so nav sync can adopt that state without reapplying it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingDynamicNavigationBlocker {
    kind: DynamicBlocker,
}

impl PendingDynamicNavigationBlocker {
    pub const fn new(kind: DynamicBlocker) -> Self {
        Self { kind }
    }

    pub const fn kind(self) -> DynamicBlocker {
        self.kind
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationSyncSet {
    DynamicBlockerRefresh,
}

type BuildingsQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static crate::gameplay::construction::prelude::Building,
        &'static GridPosition,
    ),
    With<settlement::Building>,
>;

type SitesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static crate::gameplay::construction::prelude::ConstructionTarget,
        &'static GridPosition,
    ),
    With<settlement::ConstructionSite>,
>;

type ResourceNodesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static GridPosition,
        &'static crate::gameplay::economy::ResourceNodeKind,
        Option<&'static super::resource_nodes::ForestLifecycleStage>,
    ),
    With<super::resource_nodes::ResourceNode>,
>;

type DirtyBuildingsQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static crate::gameplay::construction::prelude::Building,
        &'static GridPosition,
    ),
    (
        With<settlement::Building>,
        Or<(
            Added<settlement::Building>,
            Added<GridPosition>,
            Added<crate::gameplay::construction::prelude::Building>,
            Changed<GridPosition>,
            Changed<crate::gameplay::construction::prelude::Building>,
        )>,
    ),
>;

type DirtyResourceNodesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static GridPosition,
        &'static crate::gameplay::economy::ResourceNodeKind,
        Option<&'static super::resource_nodes::ForestLifecycleStage>,
    ),
    (
        With<super::resource_nodes::ResourceNode>,
        Or<(
            Added<super::resource_nodes::ResourceNode>,
            Added<GridPosition>,
            Added<crate::gameplay::economy::ResourceNodeKind>,
            Added<super::resource_nodes::ForestLifecycleStage>,
            Changed<GridPosition>,
            Changed<crate::gameplay::economy::ResourceNodeKind>,
            Changed<super::resource_nodes::ForestLifecycleStage>,
        )>,
    ),
>;

type DirtySitesQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static crate::gameplay::construction::prelude::ConstructionTarget,
        &'static GridPosition,
        Option<&'static PendingDynamicNavigationBlocker>,
    ),
    (
        With<settlement::ConstructionSite>,
        Or<(
            Added<settlement::ConstructionSite>,
            Added<GridPosition>,
            Added<crate::gameplay::construction::prelude::ConstructionTarget>,
            Changed<GridPosition>,
            Changed<crate::gameplay::construction::prelude::ConstructionTarget>,
        )>,
    ),
>;

#[derive(SystemParam)]
struct DynamicBlockerQueries<'w, 's> {
    buildings: BuildingsQuery<'w, 's>,
    sites: SitesQuery<'w, 's>,
    resource_nodes: ResourceNodesQuery<'w, 's>,
    dirty_buildings: DirtyBuildingsQuery<'w, 's>,
    dirty_sites: DirtySitesQuery<'w, 's>,
    dirty_resource_nodes: DirtyResourceNodesQuery<'w, 's>,
    pending_dynamic_blockers: Query<'w, 's, Entity, With<PendingDynamicNavigationBlocker>>,
}

pub struct NavigationSyncPlugin;

impl Plugin for NavigationSyncPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NavigationDynamicBlockerState>()
            .init_resource::<RemovedDynamicNavigationBlockers>()
            .configure_sets(
                FixedUpdate,
                NavigationSyncSet::DynamicBlockerRefresh
                    .after(GameplaySimulationSet::Settlement)
                    .before(GameplaySimulationSet::Ai),
            )
            .add_observer(mark_removed_dynamic_blocker_entity::<settlement::Building>)
            .add_observer(mark_removed_dynamic_blocker_entity::<settlement::ConstructionSite>)
            .add_observer(
                mark_removed_dynamic_blocker_entity::<super::resource_nodes::ResourceNode>,
            )
            .add_observer(mark_removed_dynamic_blocker_entity::<GridPosition>)
            .add_observer(
                mark_removed_dynamic_blocker_entity::<
                    crate::gameplay::construction::prelude::Building,
                >,
            )
            .add_observer(
                mark_removed_dynamic_blocker_entity::<
                    crate::gameplay::construction::prelude::ConstructionTarget,
                >,
            )
            .add_observer(
                mark_removed_dynamic_blocker_entity::<crate::gameplay::economy::ResourceNodeKind>,
            )
            .add_observer(
                mark_removed_dynamic_blocker_entity::<super::resource_nodes::ForestLifecycleStage>,
            )
            .add_systems(
                FixedUpdate,
                refresh_navigation_dynamic_blockers
                    .in_set(NavigationSyncSet::DynamicBlockerRefresh),
            );
    }
}

fn mark_removed_dynamic_blocker_entity<T: Component>(
    trigger: On<Remove, T>,
    mut removed: ResMut<RemovedDynamicNavigationBlockers>,
) {
    removed.mark(trigger.entity);
}

fn tracked_dynamic_blocker(
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    navigation: &NavigationGrid,
    entity: Entity,
    content_id: &BuildingContentId,
    anchor: GridPosition,
    kind: DynamicBlocker,
) -> Option<AppliedDynamicNavigationBlocker> {
    let footprint = match construction_catalog.lookup_building_footprint(
        content_id,
        anchor,
        navigation.cell_size(),
    ) {
        Ok(footprint) => footprint,
        Err(error) => {
            warn!(
                target: "construction",
                ?entity,
                content_id = ?content_id,
                ?anchor,
                "failed to refresh navigation blocker footprint: {error}"
            );
            return None;
        }
    };
    Some(AppliedDynamicNavigationBlocker {
        kind,
        cells: navigation.rasterize_footprint(footprint).cells().to_vec(),
    })
}

fn tracked_resource_node_blocker(
    node_catalog: &NodeCatalog,
    _entity: Entity,
    position: GridPosition,
    kind: crate::gameplay::economy::ResourceNodeKind,
    stage: Option<super::resource_nodes::ForestLifecycleStage>,
) -> Option<AppliedDynamicNavigationBlocker> {
    if !kind.definition(node_catalog).occupies_cell() {
        return None;
    }
    if stage.is_some_and(|stage| !stage.occupies_cell()) {
        return None;
    }

    Some(AppliedDynamicNavigationBlocker {
        kind: DynamicBlocker::ResourceNode,
        cells: vec![position],
    })
}

fn clear_applied_dynamic_blocker(
    navigation: &mut NavigationGrid,
    state: &mut NavigationDynamicBlockerState,
    entity: Entity,
) {
    let Some(applied) = state.applied.remove(&entity) else {
        return;
    };
    navigation.clear_dynamic_cells(&applied.cells, applied.kind);
}

fn upsert_applied_dynamic_blocker(
    navigation: &mut NavigationGrid,
    state: &mut NavigationDynamicBlockerState,
    entity: Entity,
    next: AppliedDynamicNavigationBlocker,
) {
    if state
        .applied
        .get(&entity)
        .is_some_and(|current| *current == next)
    {
        return;
    }

    clear_applied_dynamic_blocker(navigation, state, entity);
    navigation.apply_dynamic_cells(&next.cells, next.kind);
    state.applied.insert(entity, next);
}

fn initialize_dynamic_blockers(
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    node_catalog: Option<&NodeCatalog>,
    navigation: &mut NavigationGrid,
    state: &mut NavigationDynamicBlockerState,
    blockers: &DynamicBlockerQueries<'_, '_>,
) {
    navigation.clear_dynamic_blockers();
    state.applied.clear();

    for (entity, building, anchor) in &blockers.buildings {
        let Some(blocker) = tracked_dynamic_blocker(
            construction_catalog,
            navigation,
            entity,
            building.content_id(),
            *anchor,
            DynamicBlocker::Building,
        ) else {
            continue;
        };
        navigation.apply_dynamic_cells(&blocker.cells, blocker.kind);
        state.applied.insert(entity, blocker);
    }

    for (entity, target, anchor) in &blockers.sites {
        let Some(blocker) = tracked_dynamic_blocker(
            construction_catalog,
            navigation,
            entity,
            &target.0,
            *anchor,
            DynamicBlocker::ConstructionSite,
        ) else {
            continue;
        };
        navigation.apply_dynamic_cells(&blocker.cells, blocker.kind);
        state.applied.insert(entity, blocker);
    }

    if let Some(node_catalog) = node_catalog {
        for (entity, position, kind, stage) in &blockers.resource_nodes {
            let Some(blocker) = tracked_resource_node_blocker(
                node_catalog,
                entity,
                *position,
                *kind,
                stage.copied(),
            ) else {
                continue;
            };
            navigation.apply_dynamic_cells(&blocker.cells, blocker.kind);
            state.applied.insert(entity, blocker);
        }
    }

    state.initialized = true;
}

fn clear_pending_dynamic_blocker_markers(
    commands: &mut Commands,
    blockers: &DynamicBlockerQueries<'_, '_>,
) {
    for entity in &blockers.pending_dynamic_blockers {
        commands
            .entity(entity)
            .remove::<PendingDynamicNavigationBlocker>();
    }
}

fn refresh_navigation_dynamic_blockers(
    mut commands: Commands,
    maps: Option<Single<&mut NavigationGrid, With<WorldMap>>>,
    construction_catalog: Res<crate::gameplay::construction::prelude::ConstructionCatalog>,
    node_catalog: Option<Res<NodeCatalog>>,
    mut state: ResMut<NavigationDynamicBlockerState>,
    mut removed: ResMut<RemovedDynamicNavigationBlockers>,
    blockers: DynamicBlockerQueries,
) {
    let Some(navigation) = maps else {
        return;
    };
    let mut navigation = navigation.into_inner();

    if !state.initialized {
        initialize_dynamic_blockers(
            &construction_catalog,
            node_catalog.as_deref(),
            &mut navigation,
            &mut state,
            &blockers,
        );
        clear_pending_dynamic_blocker_markers(&mut commands, &blockers);
        removed.clear();
        return;
    }

    for entity in removed.take() {
        clear_applied_dynamic_blocker(&mut navigation, &mut state, entity);
    }

    for (entity, building, anchor) in &blockers.dirty_buildings {
        let Some(blocker) = tracked_dynamic_blocker(
            &construction_catalog,
            &navigation,
            entity,
            building.content_id(),
            *anchor,
            DynamicBlocker::Building,
        ) else {
            clear_applied_dynamic_blocker(&mut navigation, &mut state, entity);
            continue;
        };
        upsert_applied_dynamic_blocker(&mut navigation, &mut state, entity, blocker);
    }

    for (entity, target, anchor, pending_blocker) in &blockers.dirty_sites {
        let preapplied_site = pending_blocker
            .copied()
            .is_some_and(|pending| pending.kind() == DynamicBlocker::ConstructionSite);
        let Some(blocker) = tracked_dynamic_blocker(
            &construction_catalog,
            &navigation,
            entity,
            &target.0,
            *anchor,
            DynamicBlocker::ConstructionSite,
        ) else {
            clear_applied_dynamic_blocker(&mut navigation, &mut state, entity);
            if pending_blocker.is_some() {
                commands
                    .entity(entity)
                    .remove::<PendingDynamicNavigationBlocker>();
            }
            continue;
        };
        if preapplied_site {
            state.applied.insert(entity, blocker);
            commands
                .entity(entity)
                .remove::<PendingDynamicNavigationBlocker>();
            continue;
        }
        if pending_blocker.is_some() {
            commands
                .entity(entity)
                .remove::<PendingDynamicNavigationBlocker>();
        }
        upsert_applied_dynamic_blocker(&mut navigation, &mut state, entity, blocker);
    }

    if let Some(node_catalog) = node_catalog.as_deref() {
        for (entity, position, kind, stage) in &blockers.dirty_resource_nodes {
            let Some(blocker) = tracked_resource_node_blocker(
                node_catalog,
                entity,
                *position,
                *kind,
                stage.copied(),
            ) else {
                clear_applied_dynamic_blocker(&mut navigation, &mut state, entity);
                continue;
            };
            upsert_applied_dynamic_blocker(&mut navigation, &mut state, entity, blocker);
        }
    }
}
