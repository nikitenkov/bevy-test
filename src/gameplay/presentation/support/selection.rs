use super::shared::{grid_to_vec2, u32_to_f32};
use crate::gameplay::ai::PhysicalPosition;
use crate::gameplay::construction::components::PublicStorageCapacity;
use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionCatalog, ConstructionState, ConstructionTarget,
};
use crate::gameplay::crafting::RecipeExecutionContext;
use crate::gameplay::economy::StorageAccess;
use crate::gameplay::farming::{CultivatedField, FieldFootprint};
use crate::gameplay::jobs::{
    ClaimedByWorker, FieldWorkCell, FieldWorkStep, JobBlockedBy, JobBlocker, JobDestination,
    JobEndpoint, JobKind, JobLifecycle, JobRecipe, JobRecipeExecutionContext,
    JobRecipeExecutionPhase, JobResourceAmount, JobSource, JobWorkAmount, RecipeExecutionPhase,
};
use crate::gameplay::presentation::placeholder::PlaceholderConfigs;
use crate::gameplay::presentation::placeholder::configs::WildlifePresentationProfileConfig;
use crate::gameplay::presentation::runtime::WorldSelectionPriority;
use crate::gameplay::read_model::StructureViewQueries;
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, BuildingPlaceholder, Citizen, ConstructionSite, SettlementJob,
    StarterStash,
};
use crate::gameplay::world::{
    ExplorationPresentationMode, GridPosition, GridRect, ResourceNode, Wildlife, WildlifeSpeciesId,
    WildlifeSpeciesRegistry, WorldExplorationRead, WorldExplorationState, WorldFootprint,
};
use crate::prelude::*;

const SELECTION_MARKER_ELEVATION: f32 = 0.04;
const CITIZEN_SELECTION_SCALE: Vec3 = Vec3::new(0.7, 1.0, 0.7);
const RESOURCE_NODE_SELECTION_SCALE: Vec3 = Vec3::new(0.85, 1.0, 0.85);
const JOB_SELECTION_SCALE: Vec3 = Vec3::new(0.55, 1.0, 0.55);
const STARTER_STASH_SELECTION_SCALE_MULTIPLIERS: Vec2 = Vec2::new(0.80, 0.82);
const STRUCTURE_SELECTION_RADIUS_PADDING: f32 = 0.25;
const FIELD_SELECTION_RADIUS_PADDING: f32 = 0.18;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickVolumeSizing {
    pub elevation: f32,
    pub padding: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresentationInteractionMetadata {
    pub selection_priority: WorldSelectionPriority,
    pub pick_volume: Option<PickVolumeSizing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceNodeExplorationViewState {
    Discovered,
    DebugVisibleUndiscovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WildlifeExplorationViewState {
    Visible,
    DebugVisibleHidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectableExplorationState {
    ResourceNode(ResourceNodeExplorationViewState),
    Wildlife(WildlifeExplorationViewState),
}

pub const CITIZEN_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::Citizen,
        pick_volume: Some(PickVolumeSizing {
            elevation: 0.12,
            padding: Vec3::new(0.38, 0.72, 0.46),
        }),
    };

pub const WILDLIFE_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::Citizen,
        pick_volume: None,
    };

pub const CONSTRUCTION_SITE_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::ConstructionSite,
        pick_volume: None,
    };

pub const BUILDING_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::Building,
        pick_volume: None,
    };

pub const STARTER_STASH_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::Building,
        pick_volume: None,
    };

pub const RESOURCE_NODE_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::ResourceNode,
        pick_volume: Some(PickVolumeSizing {
            elevation: 0.08,
            padding: Vec3::new(0.44, 0.32, 0.44),
        }),
    };

pub const FIELD_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::Field,
        pick_volume: Some(PickVolumeSizing {
            elevation: 0.06,
            padding: Vec3::new(0.08, 0.22, 0.08),
        }),
    };

pub const JOB_INTERACTION_METADATA: PresentationInteractionMetadata =
    PresentationInteractionMetadata {
        selection_priority: WorldSelectionPriority::Job,
        pick_volume: None,
    };

pub fn wildlife_interaction_metadata(
    profile: &WildlifePresentationProfileConfig,
) -> PresentationInteractionMetadata {
    PresentationInteractionMetadata {
        selection_priority: WILDLIFE_INTERACTION_METADATA.selection_priority,
        pick_volume: Some(PickVolumeSizing {
            elevation: profile.pick_volume_elevation,
            padding: profile.pick_volume_padding,
        }),
    }
}

pub fn exploration_presentation_mode(
    mode: Option<&ExplorationPresentationMode>,
) -> ExplorationPresentationMode {
    mode.copied().unwrap_or_default()
}

pub fn resource_node_exploration_view_state(
    exploration: Option<WorldExplorationRead<'_>>,
    mode: ExplorationPresentationMode,
    position: GridPosition,
) -> ResourceNodeExplorationViewState {
    if matches!(mode, ExplorationPresentationMode::DebugFullVision)
        && exploration.is_some_and(|exploration| !exploration.static_source_is_known(position))
    {
        ResourceNodeExplorationViewState::DebugVisibleUndiscovered
    } else {
        ResourceNodeExplorationViewState::Discovered
    }
}

fn resource_node_is_pickable(
    exploration: Option<WorldExplorationRead<'_>>,
    mode: ExplorationPresentationMode,
    position: GridPosition,
) -> bool {
    exploration.is_none_or(|exploration| {
        matches!(mode, ExplorationPresentationMode::DebugFullVision)
            || exploration.static_source_is_known(position)
    })
}

pub fn wildlife_exploration_view_state(
    exploration: Option<WorldExplorationRead<'_>>,
    mode: ExplorationPresentationMode,
    position: Option<GridPosition>,
) -> WildlifeExplorationViewState {
    if matches!(mode, ExplorationPresentationMode::DebugFullVision)
        && exploration.is_some_and(|exploration| {
            position.is_some_and(|position| !exploration.dynamic_entity_is_visible(position))
        })
    {
        WildlifeExplorationViewState::DebugVisibleHidden
    } else {
        WildlifeExplorationViewState::Visible
    }
}

fn wildlife_is_pickable(
    exploration: Option<WorldExplorationRead<'_>>,
    mode: ExplorationPresentationMode,
    position: Option<GridPosition>,
) -> bool {
    exploration.is_none_or(|exploration| {
        matches!(mode, ExplorationPresentationMode::DebugFullVision)
            || position.is_none_or(|position| exploration.dynamic_entity_is_visible(position))
    })
}

fn selection_marker_transform_at(position: Vec2, scale: Vec3) -> (Vec3, Vec3) {
    (
        Vec3::new(position.x, SELECTION_MARKER_ELEVATION, position.y),
        scale,
    )
}

fn circular_structure_selection_marker_transform(center: Vec2, footprint: UVec2) -> (Vec3, Vec3) {
    let radius = u32_to_f32(footprint.x.max(footprint.y)) + STRUCTURE_SELECTION_RADIUS_PADDING;
    selection_marker_transform_at(center, Vec3::new(radius, 1.0, radius))
}

fn starter_stash_selection_marker_transform(position: GridPosition) -> (Vec3, Vec3) {
    let transform =
        crate::gameplay::presentation::placeholder::starter_stash_visual_transform(position);
    selection_marker_transform_at(
        Vec2::new(transform.translation.x, transform.translation.z),
        Vec3::new(
            transform.scale.x * STARTER_STASH_SELECTION_SCALE_MULTIPLIERS.x,
            1.0,
            transform.scale.z * STARTER_STASH_SELECTION_SCALE_MULTIPLIERS.y,
        ),
    )
}

type JobComponentsQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static BelongsToSettlement,
        &'static JobKind,
        &'static JobLifecycle,
        &'static JobSource,
        &'static JobDestination,
        Option<&'static ClaimedByWorker>,
        Option<&'static JobBlockedBy>,
        Option<&'static JobResourceAmount>,
        Option<&'static JobWorkAmount>,
        Option<&'static JobRecipe>,
        Option<&'static JobRecipeExecutionContext>,
        Option<&'static JobRecipeExecutionPhase>,
        Option<&'static FieldWorkStep>,
        Option<&'static FieldWorkCell>,
    ),
    With<SettlementJob>,
>;

type StoragePositionQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static BelongsToSettlement,
        &'static StorageAccess,
        &'static PublicStorageCapacity,
    ),
>;

#[derive(SystemParam)]
pub struct JobReadModelQueries<'w, 's> {
    jobs: JobComponentsQuery<'w, 's>,
    storage: StoragePositionQuery<'w, 's>,
}

#[derive(SystemParam)]
pub struct PresentationSpatialQueries<'w, 's> {
    construction_catalog: Res<'w, ConstructionCatalog>,
    spatial: Query<
        'w,
        's,
        (
            Option<&'static crate::gameplay::world::HarvestFacetOf>,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
            Option<&'static crate::gameplay::settlement::Building>,
            Option<&'static ConstructionTarget>,
        ),
    >,
}

#[derive(SystemParam)]
pub struct InspectableQueries<'w, 's> {
    citizens: Query<'w, 's, (), With<Citizen>>,
    wildlife: Query<'w, 's, Option<&'static GridPosition>, With<Wildlife>>,
    construction_sites: Query<'w, 's, (), With<ConstructionSite>>,
    buildings: Query<'w, 's, (), Or<(With<Building>, With<BuildingPlaceholder>)>>,
    starter_stashes: Query<'w, 's, (), With<StarterStash>>,
    resource_nodes: Query<'w, 's, &'static GridPosition, With<ResourceNode>>,
    fields: Query<'w, 's, &'static FieldFootprint, With<CultivatedField>>,
    jobs: Query<'w, 's, (), With<SettlementJob>>,
    fauna_species: Query<'w, 's, &'static WildlifeSpeciesId>,
    placeholder_configs: Option<Res<'w, PlaceholderConfigs>>,
    wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
    exploration: Option<Res<'w, WorldExplorationState>>,
    exploration_mode: Option<Res<'w, ExplorationPresentationMode>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectableEntity {
    Citizen(Entity),
    Wildlife(Entity),
    ConstructionSite(Entity),
    Building(Entity),
    StarterStash(Entity),
    ResourceNode(Entity),
    CultivatedField(Entity),
    Job(Entity),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobRecipeSnapshot {
    pub recipe: crate::gameplay::crafting::RecipeId,
    pub execution_context: RecipeExecutionContext,
    pub phase: RecipeExecutionPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobSnapshot {
    pub entity: Entity,
    pub settlement: Entity,
    pub kind: JobKind,
    pub lifecycle: JobLifecycle,
    pub source: JobEndpoint,
    pub destination: JobEndpoint,
    pub claimed_by: Option<Entity>,
    pub blocker: Option<JobBlocker>,
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: Option<u16>,
    pub field_work_step: Option<FieldWorkStep>,
    pub field_work_cell: Option<GridPosition>,
    pub recipe: Option<JobRecipeSnapshot>,
}

impl JobReadModelQueries<'_, '_> {
    pub fn collect_job_snapshots(&self) -> Vec<JobSnapshot> {
        self.jobs.iter().map(job_snapshot_from_components).collect()
    }

    pub fn snapshot_for_entity(&self, entity: Entity) -> Option<JobSnapshot> {
        self.jobs.get(entity).ok().map(job_snapshot_from_components)
    }

    pub fn resolve_job_marker_position(
        &self,
        spatial: &PresentationSpatialQueries,
        snapshot: JobSnapshot,
    ) -> Option<Vec3> {
        resolve_job_marker_position_with(snapshot, |endpoint| match endpoint {
            JobEndpoint::Entity(entity) => spatial.resolve_entity_world_position(entity),
            JobEndpoint::AnyPublicStorage => {
                self.resolve_public_storage_position(spatial, snapshot.settlement)
            }
            JobEndpoint::None => None,
        })
    }

    fn resolve_public_storage_position(
        &self,
        spatial: &PresentationSpatialQueries,
        settlement: Entity,
    ) -> Option<Vec2> {
        self.storage
            .iter()
            .find(|(_, belongs_to, access, _)| {
                belongs_to.settlement() == settlement && **access == StorageAccess::Public
            })
            .and_then(|(entity, _, _, _)| spatial.resolve_entity_world_position(entity))
    }
}

impl PresentationSpatialQueries<'_, '_> {
    pub fn grid_position(&self, entity: Entity) -> Option<GridPosition> {
        self.spatial
            .get(entity)
            .ok()
            .and_then(|(_, _, position, _, _)| position.copied())
    }

    pub fn resolve_entity_world_position(&self, entity: Entity) -> Option<Vec2> {
        let (owner, physical, position, _, target) = self.spatial.get(entity).ok()?;

        if let Some(owner) = owner.copied() {
            return self.resolve_entity_world_position(owner.owner());
        }

        if let Some(physical) = physical {
            return Some(physical.0);
        }

        if let Some(position) = position {
            return Some(grid_to_vec2(*position));
        }

        if let (Some(target), Some(position)) = (target, position) {
            return Some(footprint_center(
                &self.construction_catalog,
                &target.0,
                *position,
            ));
        }

        None
    }
}

impl InspectableQueries<'_, '_> {
    fn exploration_read(&self) -> Option<WorldExplorationRead<'_>> {
        self.exploration
            .as_deref()
            .map(WorldExplorationRead::from_state)
    }

    fn inspectable_exploration_state_for(
        &self,
        entity: Entity,
        inspectable: InspectableEntity,
    ) -> Option<InspectableExplorationState> {
        let exploration = self.exploration_read();
        let mode = exploration_presentation_mode(self.exploration_mode.as_deref());
        match inspectable {
            InspectableEntity::ResourceNode(_) => {
                let position = *self.resource_nodes.get(entity).ok()?;
                Some(InspectableExplorationState::ResourceNode(
                    resource_node_exploration_view_state(exploration, mode, position),
                ))
            }
            InspectableEntity::Wildlife(_) => {
                let position = self.wildlife.get(entity).ok()?.copied();
                Some(InspectableExplorationState::Wildlife(
                    wildlife_exploration_view_state(exploration, mode, position),
                ))
            }
            _ => None,
        }
    }

    pub fn inspectable_exploration_state(
        &self,
        entity: Entity,
    ) -> Option<InspectableExplorationState> {
        let inspectable = self.classify_inspectable_entity(entity)?;
        self.inspectable_exploration_state_for(entity, inspectable)
    }

    pub fn classify_inspectable_entity(&self, entity: Entity) -> Option<InspectableEntity> {
        if self.citizens.get(entity).is_ok() {
            return Some(InspectableEntity::Citizen(entity));
        }
        if self.wildlife.get(entity).ok().is_some_and(|position| {
            wildlife_is_pickable(
                self.exploration_read(),
                exploration_presentation_mode(self.exploration_mode.as_deref()),
                position.copied(),
            )
        }) {
            return Some(InspectableEntity::Wildlife(entity));
        }
        if self.construction_sites.get(entity).is_ok() {
            return Some(InspectableEntity::ConstructionSite(entity));
        }
        if self.buildings.get(entity).is_ok() {
            return Some(InspectableEntity::Building(entity));
        }
        if self.starter_stashes.get(entity).is_ok() {
            return Some(InspectableEntity::StarterStash(entity));
        }
        if self
            .resource_nodes
            .get(entity)
            .ok()
            .is_some_and(|position| {
                resource_node_is_pickable(
                    self.exploration_read(),
                    exploration_presentation_mode(self.exploration_mode.as_deref()),
                    *position,
                )
            })
        {
            return Some(InspectableEntity::ResourceNode(entity));
        }
        if self.fields.get(entity).is_ok() {
            return Some(InspectableEntity::CultivatedField(entity));
        }
        if self.jobs.get(entity).is_ok() {
            return Some(InspectableEntity::Job(entity));
        }
        None
    }

    pub fn matches_selected_inspection_projection(
        &self,
        selected_entity: Option<Entity>,
        current: crate::gameplay::read_model::SelectedInspectionProjection,
    ) -> bool {
        if current.selected_entity() != selected_entity {
            return false;
        }

        let Some(selected_entity) = selected_entity else {
            return true;
        };
        let next_inspectable = self.classify_inspectable_entity(selected_entity);
        if current.selected_inspectable() != next_inspectable {
            return false;
        }

        current.selected_exploration_state()
            == next_inspectable.and_then(|_| self.inspectable_exploration_state(selected_entity))
    }

    fn wildlife_scale(&self, entity: Entity) -> Option<Vec3> {
        self.fauna_species
            .get(entity)
            .ok()
            .copied()
            .and_then(|species| {
                self.placeholder_configs.as_deref().and_then(|configs| {
                    configs
                        .wildlife_presentation_profile(
                            self.wildlife_registry.visual_family(species),
                        )
                        .map(|profile| profile.selection_scale)
                })
            })
    }
}

fn field_selection_marker_transform(footprint: &FieldFootprint) -> Option<(Vec3, Vec3)> {
    let rect = footprint.bounds()?;
    let center = field_rect_center(rect);
    let radius = u32_to_f32(rect.size.x.max(rect.size.y)) + FIELD_SELECTION_RADIUS_PADDING;
    Some(selection_marker_transform_at(
        center,
        Vec3::new(radius, 1.0, radius),
    ))
}

#[cfg(test)]
pub fn collect_job_snapshots(world: &mut World) -> Vec<JobSnapshot> {
    let mut system_state = SystemState::<JobReadModelQueries>::new(world);
    let queries = system_state.get(world);
    queries.collect_job_snapshots()
}

#[cfg(test)]
pub fn resolve_job_marker_position(world: &mut World, snapshot: JobSnapshot) -> Option<Vec3> {
    let mut system_state =
        SystemState::<(PresentationSpatialQueries, JobReadModelQueries)>::new(world);
    let (spatial, jobs) = system_state.get(world);
    jobs.resolve_job_marker_position(&spatial, snapshot)
}

pub fn selected_marker_transform(
    inspectables: &InspectableQueries<'_, '_>,
    spatial: &PresentationSpatialQueries<'_, '_>,
    structure_views: &StructureViewQueries<'_, '_>,
    jobs: &JobReadModelQueries<'_, '_>,
    entity: Entity,
) -> Option<(Vec3, Vec3)> {
    match inspectables.classify_inspectable_entity(entity)? {
        InspectableEntity::Citizen(entity) => {
            let position = spatial.resolve_entity_world_position(entity)?;
            Some(selection_marker_transform_at(
                position,
                CITIZEN_SELECTION_SCALE,
            ))
        }
        InspectableEntity::Wildlife(entity) => {
            let position = spatial.resolve_entity_world_position(entity)?;
            let scale = inspectables.wildlife_scale(entity)?;
            Some(selection_marker_transform_at(position, scale))
        }
        InspectableEntity::ConstructionSite(entity) => {
            let context = structure_views.collect_structure_view_context(entity)?;
            let shared = context.shared();
            let center =
                WorldFootprint::from_grid_anchor(shared.anchor, shared.definition.footprint, 1)
                    .center;
            Some(circular_structure_selection_marker_transform(
                center,
                shared.definition.footprint,
            ))
        }
        InspectableEntity::Building(entity) => {
            let context = structure_views.collect_structure_view_context(entity)?;
            let shared = context.shared();
            let center =
                WorldFootprint::from_grid_anchor(shared.anchor, shared.definition.footprint, 1)
                    .center;
            Some(circular_structure_selection_marker_transform(
                center,
                shared.definition.footprint,
            ))
        }
        InspectableEntity::StarterStash(entity) => Some(starter_stash_selection_marker_transform(
            spatial.grid_position(entity)?,
        )),
        InspectableEntity::ResourceNode(entity) => {
            let position = spatial.resolve_entity_world_position(entity)?;
            Some(selection_marker_transform_at(
                position,
                RESOURCE_NODE_SELECTION_SCALE,
            ))
        }
        InspectableEntity::CultivatedField(entity) => {
            field_selection_marker_transform(inspectables.fields.get(entity).ok()?)
        }
        InspectableEntity::Job(entity) => {
            let snapshot = jobs.snapshot_for_entity(entity)?;
            let position = jobs.resolve_job_marker_position(spatial, snapshot)?;
            Some(selection_marker_transform_at(
                Vec2::new(position.x, position.z),
                JOB_SELECTION_SCALE,
            ))
        }
    }
}

#[cfg(test)]
pub fn classify_inspectable_entity(world: &World, entity: Entity) -> Option<InspectableEntity> {
    if world.get::<Citizen>(entity).is_some() {
        return Some(InspectableEntity::Citizen(entity));
    }
    if world.get::<Wildlife>(entity).is_some() {
        return Some(InspectableEntity::Wildlife(entity));
    }
    if world.get::<ConstructionSite>(entity).is_some() {
        return Some(InspectableEntity::ConstructionSite(entity));
    }
    if world.get::<Building>(entity).is_some() {
        return Some(InspectableEntity::Building(entity));
    }
    if world.get::<BuildingPlaceholder>(entity).is_some() {
        return Some(InspectableEntity::Building(entity));
    }
    if world.get::<StarterStash>(entity).is_some() {
        return Some(InspectableEntity::StarterStash(entity));
    }
    if world.get::<ResourceNode>(entity).is_some() {
        return Some(InspectableEntity::ResourceNode(entity));
    }
    if world.get::<CultivatedField>(entity).is_some()
        && world.get::<FieldFootprint>(entity).is_some()
    {
        return Some(InspectableEntity::CultivatedField(entity));
    }
    if world.get::<SettlementJob>(entity).is_some() {
        return Some(InspectableEntity::Job(entity));
    }
    None
}

pub fn is_blocked_construction_site(
    site: Entity,
    settlement: Entity,
    state: ConstructionState,
    jobs: &[JobSnapshot],
) -> bool {
    if matches!(
        state,
        ConstructionState::UnderConstruction | ConstructionState::Completed
    ) {
        return false;
    }

    !jobs.iter().any(|job| {
        job.settlement == settlement
            && !job.lifecycle.is_terminal()
            && matches!(
                job.kind,
                JobKind::HaulToConstruction | JobKind::ConstructionWork
            )
            && (job.destination == JobEndpoint::Entity(site)
                || job.source == JobEndpoint::Entity(site))
    })
}

pub fn footprint_center(
    construction_catalog: &ConstructionCatalog,
    building: impl Into<BuildingContentId>,
    anchor: GridPosition,
) -> Vec2 {
    let building = building.into();
    match construction_catalog.lookup_building_footprint(&building, anchor, 1) {
        Ok(footprint) => footprint.center,
        Err(error) => {
            warn!(
                target: "construction",
                building = ?building,
                ?anchor,
                "failed to resolve footprint center: {error}"
            );
            grid_to_vec2(anchor)
        }
    }
}

pub fn job_snapshot_from_components(
    (
        entity,
        belongs_to,
        kind,
        lifecycle,
        source,
        destination,
        claimed_by,
        blocked_by,
        resource_amount,
        work_amount,
        recipe,
        recipe_execution_context,
        recipe_execution_phase,
        field_work_step,
        field_work_cell,
    ): (
        Entity,
        &BelongsToSettlement,
        &JobKind,
        &JobLifecycle,
        &JobSource,
        &JobDestination,
        Option<&ClaimedByWorker>,
        Option<&JobBlockedBy>,
        Option<&JobResourceAmount>,
        Option<&JobWorkAmount>,
        Option<&JobRecipe>,
        Option<&JobRecipeExecutionContext>,
        Option<&JobRecipeExecutionPhase>,
        Option<&FieldWorkStep>,
        Option<&FieldWorkCell>,
    ),
) -> JobSnapshot {
    JobSnapshot {
        entity,
        settlement: belongs_to.settlement(),
        kind: *kind,
        lifecycle: *lifecycle,
        source: source.0,
        destination: destination.0,
        claimed_by: claimed_by.map(|claimed| claimed.worker()),
        blocker: blocked_by.copied().map(JobBlockedBy::blocker),
        resource_amount: resource_amount.copied(),
        work_amount: work_amount.map(|amount| amount.0),
        field_work_step: field_work_step.copied(),
        field_work_cell: field_work_cell.map(|cell| cell.grid_position()),
        recipe: recipe.map(|recipe| JobRecipeSnapshot {
            recipe: recipe.0,
            execution_context: recipe_execution_context
                .map_or(RecipeExecutionContext::Workstation, |context| context.0),
            phase: recipe_execution_phase.map_or(RecipeExecutionPhase::Attended, |phase| phase.0),
        }),
    }
}

pub fn resolve_job_marker_position_with(
    snapshot: JobSnapshot,
    mut resolve_endpoint: impl FnMut(JobEndpoint) -> Option<Vec2>,
) -> Option<Vec3> {
    let base = snapshot
        .field_work_cell
        .map(grid_to_vec2)
        .or_else(|| resolve_endpoint(snapshot.source))
        .or_else(|| resolve_endpoint(snapshot.destination))?;
    Some(Vec3::new(
        base.x + job_marker_horizontal_offset(snapshot.entity).x,
        0.95,
        base.y + job_marker_horizontal_offset(snapshot.entity).y,
    ))
}

pub fn job_marker_horizontal_offset(entity: Entity) -> Vec2 {
    match entity.index().index() % 5 {
        0 => Vec2::new(0.35, 0.00),
        1 => Vec2::new(-0.30, 0.18),
        2 => Vec2::new(0.12, -0.32),
        3 => Vec2::new(0.30, 0.28),
        _ => Vec2::new(-0.22, -0.26),
    }
}

#[derive(Clone, Copy, Debug)]
pub enum GroundPickGeometry {
    Point {
        center: Vec2,
        max_distance: f32,
    },
    MapPoint {
        center: Vec2,
        max_distance: f32,
    },
    GridRect {
        rect: crate::gameplay::world::GridRect,
        center: Vec2,
    },
}

impl GroundPickGeometry {
    pub fn distance_if_hit(&self, point: Vec2, cell: Option<GridPosition>) -> Option<f32> {
        match *self {
            Self::Point {
                center,
                max_distance,
            } => {
                let d = center.distance(point);
                if d <= max_distance { Some(d) } else { None }
            }
            Self::MapPoint {
                center,
                max_distance,
            } => {
                if cell.is_some() {
                    let d = center.distance(point);
                    if d <= max_distance { Some(d) } else { None }
                } else {
                    None
                }
            }
            Self::GridRect { rect, center } => {
                if let Some(c) = cell
                    && rect.contains(c)
                {
                    return Some(center.distance(point));
                }
                None
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GroundPickCandidate {
    pub entity: Entity,
    pub priority: u8,
    pub geometry: GroundPickGeometry,
}

#[derive(SystemParam)]
pub struct GroundPickProjectionQueries<'w, 's> {
    construction_catalog: Res<'w, ConstructionCatalog>,
    exploration: Option<Res<'w, WorldExplorationState>>,
    exploration_mode: Option<Res<'w, ExplorationPresentationMode>>,
    citizens: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
        ),
        With<Citizen>,
    >,
    wildlife: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static PhysicalPosition>,
            Option<&'static GridPosition>,
        ),
        With<Wildlife>,
    >,
    buildings: Query<
        'w,
        's,
        (
            Entity,
            &'static GridPosition,
            &'static crate::gameplay::construction::prelude::Building,
        ),
        With<Building>,
    >,
    sites: Query<'w, 's, (Entity, &'static GridPosition, &'static ConstructionTarget)>,
    stashes: Query<'w, 's, (Entity, &'static GridPosition), With<StarterStash>>,
    nodes: Query<'w, 's, (Entity, &'static GridPosition), With<ResourceNode>>,
    fields: Query<'w, 's, (Entity, &'static FieldFootprint), With<CultivatedField>>,
    jobs: JobReadModelQueries<'w, 's>,
    spatial: PresentationSpatialQueries<'w, 's>,
}

impl GroundPickProjectionQueries<'_, '_> {
    pub fn collect_candidates(&self) -> Vec<GroundPickCandidate> {
        let mut candidates = Vec::new();
        let exploration = self
            .exploration
            .as_deref()
            .map(WorldExplorationRead::from_state);
        let mode = exploration_presentation_mode(self.exploration_mode.as_deref());

        for (entity, physical, grid) in self.citizens.iter() {
            if let Some(center) = physical
                .map(|p| p.0)
                .or_else(|| grid.map(|g| grid_to_vec2(*g)))
            {
                candidates.push(GroundPickCandidate {
                    entity,
                    priority: CITIZEN_INTERACTION_METADATA.selection_priority.rank(),
                    geometry: GroundPickGeometry::Point {
                        center,
                        max_distance: 0.55,
                    },
                });
            }
        }

        for (entity, physical, grid) in self.wildlife.iter() {
            if !wildlife_is_pickable(exploration, mode, grid.copied()) {
                continue;
            }
            if let Some(center) = physical
                .map(|p| p.0)
                .or_else(|| grid.map(|g| grid_to_vec2(*g)))
            {
                candidates.push(GroundPickCandidate {
                    entity,
                    priority: WILDLIFE_INTERACTION_METADATA.selection_priority.rank(),
                    geometry: GroundPickGeometry::Point {
                        center,
                        max_distance: 0.55,
                    },
                });
            }
        }

        for (entity, anchor, building) in self.buildings.iter() {
            let content_id = building.content_id();
            let Some(definition) = self.construction_catalog.definition(content_id) else {
                continue;
            };
            let rect = crate::gameplay::world::GridRect::new(
                anchor.0.x,
                anchor.0.y,
                definition.footprint.x,
                definition.footprint.y,
            );
            let center = footprint_center(&self.construction_catalog, content_id.clone(), *anchor);
            candidates.push(GroundPickCandidate {
                entity,
                priority: BUILDING_INTERACTION_METADATA.selection_priority.rank(),
                geometry: GroundPickGeometry::GridRect { rect, center },
            });
        }

        for (entity, anchor, target) in self.sites.iter() {
            let Some(definition) = self.construction_catalog.definition(&target.0) else {
                continue;
            };
            let rect = crate::gameplay::world::GridRect::new(
                anchor.0.x,
                anchor.0.y,
                definition.footprint.x,
                definition.footprint.y,
            );
            let center = footprint_center(&self.construction_catalog, &target.0, *anchor);
            candidates.push(GroundPickCandidate {
                entity,
                priority: CONSTRUCTION_SITE_INTERACTION_METADATA
                    .selection_priority
                    .rank(),
                geometry: GroundPickGeometry::GridRect { rect, center },
            });
        }

        for (entity, position) in self.stashes.iter() {
            let rect = crate::gameplay::world::GridRect::new(position.0.x, position.0.y, 1, 1);
            let center = grid_to_vec2(*position);
            candidates.push(GroundPickCandidate {
                entity,
                priority: STARTER_STASH_INTERACTION_METADATA.selection_priority.rank(),
                geometry: GroundPickGeometry::GridRect { rect, center },
            });
        }

        for (entity, position) in self.nodes.iter() {
            if !resource_node_is_pickable(exploration, mode, *position) {
                continue;
            }
            let center = grid_to_vec2(*position);
            candidates.push(GroundPickCandidate {
                entity,
                priority: RESOURCE_NODE_INTERACTION_METADATA.selection_priority.rank(),
                geometry: GroundPickGeometry::MapPoint {
                    center,
                    max_distance: 0.7,
                },
            });
        }

        for (entity, footprint) in self.fields.iter() {
            let Some(rect) = footprint.bounds() else {
                continue;
            };
            candidates.push(GroundPickCandidate {
                entity,
                priority: FIELD_INTERACTION_METADATA.selection_priority.rank(),
                geometry: GroundPickGeometry::GridRect {
                    rect,
                    center: field_rect_center(rect),
                },
            });
        }

        for snapshot in self.jobs.collect_job_snapshots() {
            if snapshot.lifecycle.is_terminal() {
                continue;
            }
            if let Some(marker_position) = self
                .jobs
                .resolve_job_marker_position(&self.spatial, snapshot)
            {
                let center = Vec2::new(marker_position.x, marker_position.z);
                candidates.push(GroundPickCandidate {
                    entity: snapshot.entity,
                    priority: JOB_INTERACTION_METADATA.selection_priority.rank(),
                    geometry: GroundPickGeometry::Point {
                        center,
                        max_distance: 0.5,
                    },
                });
            }
        }

        candidates
    }
}

fn field_rect_center(rect: GridRect) -> Vec2 {
    let min = grid_to_vec2(GridPosition(rect.min)) - Vec2::splat(0.5);
    min + Vec2::new(u32_to_f32(rect.size.x) / 2.0, u32_to_f32(rect.size.y) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::presentation::placeholder::configs::WildlifePieceBuilderId;
    use crate::gameplay::presentation::placeholder::starter_stash_visual_transform;

    fn entity_with_index(index: u32) -> Entity {
        Entity::from_raw_u32(index).expect("small test indices should form valid entities")
    }

    #[test]
    fn job_marker_horizontal_offset_cycles_through_the_shared_layout() {
        assert_eq!(
            job_marker_horizontal_offset(entity_with_index(0)),
            Vec2::new(0.35, 0.00)
        );
        assert_eq!(
            job_marker_horizontal_offset(entity_with_index(1)),
            Vec2::new(-0.30, 0.18)
        );
        assert_eq!(
            job_marker_horizontal_offset(entity_with_index(2)),
            Vec2::new(0.12, -0.32)
        );
        assert_eq!(
            job_marker_horizontal_offset(entity_with_index(3)),
            Vec2::new(0.30, 0.28)
        );
        assert_eq!(
            job_marker_horizontal_offset(entity_with_index(4)),
            Vec2::new(-0.22, -0.26)
        );
        assert_eq!(
            job_marker_horizontal_offset(entity_with_index(5)),
            Vec2::new(0.35, 0.00)
        );
    }

    #[test]
    fn resolve_job_marker_position_with_prefers_source_then_destination() {
        let snapshot = JobSnapshot {
            entity: entity_with_index(6),
            settlement: entity_with_index(99),
            kind: JobKind::Harvest,
            lifecycle: JobLifecycle::Open,
            source: JobEndpoint::Entity(entity_with_index(10)),
            destination: JobEndpoint::Entity(entity_with_index(11)),
            claimed_by: None,
            blocker: None,
            resource_amount: None,
            work_amount: None,
            field_work_step: None,
            field_work_cell: None,
            recipe: None,
        };

        let source_position = Vec2::new(4.0, 8.0);
        let destination_position = Vec2::new(12.0, 16.0);

        let from_source = resolve_job_marker_position_with(snapshot, |endpoint| match endpoint {
            JobEndpoint::Entity(entity) if entity == entity_with_index(10) => Some(source_position),
            JobEndpoint::Entity(entity) if entity == entity_with_index(11) => {
                Some(destination_position)
            }
            _ => None,
        })
        .unwrap();
        assert_eq!(from_source, Vec3::new(3.7, 0.95, 8.18));

        let from_destination =
            resolve_job_marker_position_with(snapshot, |endpoint| match endpoint {
                JobEndpoint::Entity(entity) if entity == entity_with_index(11) => {
                    Some(destination_position)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(from_destination, Vec3::new(11.7, 0.95, 16.18));
    }

    #[test]
    fn resolve_job_marker_position_with_prefers_field_work_cell_when_present() {
        let snapshot = JobSnapshot {
            entity: entity_with_index(7),
            settlement: entity_with_index(99),
            kind: JobKind::FieldWork,
            lifecycle: JobLifecycle::Open,
            source: JobEndpoint::Entity(entity_with_index(10)),
            destination: JobEndpoint::None,
            claimed_by: None,
            blocker: None,
            resource_amount: None,
            work_amount: Some(7),
            field_work_step: Some(FieldWorkStep::Sowing),
            field_work_cell: Some(GridPosition::new(4, 6)),
            recipe: None,
        };

        let positioned = resolve_job_marker_position_with(snapshot, |_| None).unwrap();

        assert_eq!(positioned, Vec3::new(4.62, 0.95, 6.18));
    }

    #[test]
    fn wildlife_interaction_metadata_uses_authored_pick_volume_fields() {
        let profile = WildlifePresentationProfileConfig {
            alive_root_material: "alive_root".into(),
            detail_material: "detail".into(),
            accent_material: "accent".into(),
            dead_root_material: "dead_root".into(),
            dead_detail_material: "dead_detail".into(),
            dead_accent_material: "dead_accent".into(),
            alive_root_scale: Vec3::new(1.2, 1.4, 1.1),
            dead_root_scale: Vec3::new(1.0, 0.8, 1.0),
            bob_amplitude: 0.05,
            alive_ground_contact_scale: Vec3::new(0.5, 0.1, 0.5),
            dead_ground_contact_scale: Vec3::new(0.6, 0.1, 0.6),
            pick_volume_elevation: 0.18,
            pick_volume_padding: Vec3::new(0.22, 0.44, 0.28),
            selection_scale: Vec3::new(0.9, 1.0, 1.1),
            piece_builder: WildlifePieceBuilderId::from("pig"),
        };

        assert_eq!(
            wildlife_interaction_metadata(&profile),
            PresentationInteractionMetadata {
                selection_priority: WILDLIFE_INTERACTION_METADATA.selection_priority,
                pick_volume: Some(PickVolumeSizing {
                    elevation: 0.18,
                    padding: Vec3::new(0.22, 0.44, 0.28),
                }),
            }
        );
    }

    #[test]
    fn circular_structure_selection_marker_transform_uses_shared_padding() {
        assert_eq!(
            circular_structure_selection_marker_transform(Vec2::new(6.5, 8.5), UVec2::new(2, 4)),
            (
                Vec3::new(6.5, SELECTION_MARKER_ELEVATION, 8.5),
                Vec3::new(4.25, 1.0, 4.25),
            )
        );
    }

    #[test]
    fn starter_stash_selection_marker_transform_tracks_shared_visual_scale() {
        let position = GridPosition::new(5, 7);
        let visual = starter_stash_visual_transform(position);

        assert_eq!(
            starter_stash_selection_marker_transform(position),
            (
                Vec3::new(
                    visual.translation.x,
                    SELECTION_MARKER_ELEVATION,
                    visual.translation.z,
                ),
                Vec3::new(visual.scale.x * 0.80, 1.0, visual.scale.z * 0.82),
            )
        );
    }
}
