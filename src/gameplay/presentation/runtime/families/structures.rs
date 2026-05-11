use super::*;
use crate::gameplay::construction::components::{
    ActiveBuilderLimit, ActiveBuilders, ActiveWorkstationWorkers, ConstructionMaterialRequirements,
    PublicStorageCapacity, RemainingConstructionWork, WorkstationCapacity,
};
use crate::gameplay::construction::lifecycle::ConstructionSiteLifecycle;
use crate::gameplay::construction::workstation::WorkstationBufferEntities;
use crate::gameplay::economy::{Inventory, StorageAccess};
use crate::gameplay::presentation::placeholder::{
    PlaceholderAssets, PlaceholderConfigs, PlaceholderVisualSpec, building_placeholder_visual_spec,
    construction_site_placeholder_visual_spec,
};
use crate::gameplay::presentation::support::{
    BUILDING_INTERACTION_METADATA, CONSTRUCTION_SITE_INTERACTION_METADATA, JobReadModelQueries,
    JobSnapshot, is_blocked_construction_site,
};
use crate::gameplay::read_model::{
    BuildingViewComponents, collect_building_view_context, collect_construction_site_view_context,
};
use crate::gameplay::settlement::{Building, ConstructionSite};
use crate::prelude::ConstructionCatalog;

pub const CONSTRUCTION_SITE_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::CONSTRUCTION_SITE_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "ConstructionSite",
            selection_priority: CONSTRUCTION_SITE_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_construction_site_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CONFIGS.bits()
                    | FamilyVisualResourceDependencies::CONSTRUCTION_CATALOG.bits(),
            ),
            dependent_lanes: PresentationDirty::from_bits_retain(
                PresentationDirty::JOB_VISUALS.bits(),
            ),
        },
    },
    add_to_app: register_construction_site_visual_family,
    #[cfg(test)]
    add_to_schedule: register_construction_site_visual_family_schedule,
};

pub const BUILDING_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::BUILDING_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "Building",
            selection_priority: BUILDING_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_building_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CONFIGS.bits()
                    | FamilyVisualResourceDependencies::CONSTRUCTION_CATALOG.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_building_visual_family,
    #[cfg(test)]
    add_to_schedule: register_building_visual_family_schedule,
};

#[derive(SystemParam)]
pub struct BuildingEntityQueries<'w, 's> {
    construction_catalog: Res<'w, ConstructionCatalog>,
    buildings: Query<
        'w,
        's,
        (
            &'static GridPosition,
            &'static Building,
            Option<&'static Inventory>,
            Option<&'static PublicStorageCapacity>,
            Option<&'static StorageAccess>,
            Option<&'static WorkstationCapacity>,
            Option<&'static WorkstationBufferEntities>,
            Option<&'static ActiveWorkstationWorkers>,
            &'static crate::gameplay::presentation::placeholder::StructurePlaceholderProfile,
        ),
    >,
    workstation_buffer_inventories: Query<'w, 's, &'static Inventory>,
}

#[derive(SystemParam)]
pub struct ConstructionSiteEntityQueries<'w, 's> {
    construction_catalog: Res<'w, ConstructionCatalog>,
    construction_sites: Query<
        'w,
        's,
        (
            &'static GridPosition,
            &'static ConstructionTarget,
            &'static ConstructionMaterialRequirements,
            &'static Inventory,
            &'static RemainingConstructionWork,
            Option<&'static ActiveBuilderLimit>,
            Option<&'static ActiveBuilders>,
            &'static BelongsToSettlement,
            &'static crate::gameplay::presentation::placeholder::StructurePlaceholderProfile,
        ),
    >,
}

#[derive(SystemParam)]
struct ConstructionSiteVisualRuntime<'w, 's> {
    job_queries: JobReadModelQueries<'w, 's>,
    queries: ConstructionSiteEntityQueries<'w, 's>,
}

fn register_building_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_building_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_building_visual_family_schedule(
    schedule: &mut Schedule,
    family: FamilyVisualDefinition,
) {
    schedule.add_systems(
        sync_building_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn register_construction_site_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_construction_site_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_construction_site_visual_family_schedule(
    schedule: &mut Schedule,
    family: FamilyVisualDefinition,
) {
    schedule.add_systems(
        sync_construction_site_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[allow(clippy::too_many_arguments)]
fn sync_building_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    configs: Res<PlaceholderConfigs>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    building_entities: Query<Entity, With<Building>>,
    queries: BuildingEntityQueries,
) {
    sync_landmark_family_visuals(
        &mut commands,
        &pieces_query,
        &building_entities,
        &queries,
        BUILDING_VISUAL_FAMILY.definition.runtime,
        None,
        |queries, entity| building_visual_spec(queries, entity, &assets, &configs),
    );
}

#[allow(clippy::too_many_arguments)]
fn sync_construction_site_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    configs: Res<PlaceholderConfigs>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    construction_site_entities: Query<Entity, With<ConstructionSite>>,
    runtime: ConstructionSiteVisualRuntime,
) {
    let job_snapshots = runtime.job_queries.collect_job_snapshots();
    sync_landmark_family_visuals(
        &mut commands,
        &pieces_query,
        &construction_site_entities,
        &runtime.queries,
        CONSTRUCTION_SITE_VISUAL_FAMILY.definition.runtime,
        None,
        |queries, entity| {
            construction_site_visual_spec(queries, &job_snapshots, entity, &assets, &configs)
        },
    );
}

pub fn building_visual_spec(
    queries: &BuildingEntityQueries,
    entity: Entity,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    queries.buildings.extract_descriptor(
        entity,
        |(
            anchor,
            building,
            inventory,
            storage_capacity,
            storage_access,
            workstation_capacity,
            workstation_buffer_entities,
            active_workers,
            profile,
        )| {
            let workstation_buffers = workstation_buffer_entities.and_then(|buffer_entities| {
                buffer_entities.snapshot(&queries.workstation_buffer_inventories)
            });
            let structure = collect_building_view_context(
                &queries.construction_catalog,
                entity,
                building.content_id().clone(),
                *anchor,
                BuildingViewComponents {
                    inventory,
                    storage_capacity,
                    storage_access,
                    workstation_capacity,
                    workstation_buffers,
                    active_workers,
                },
            )
            .ok()?;
            let shared = structure.shared();
            structure.building()?;
            building_placeholder_visual_spec(
                profile,
                &queries.construction_catalog,
                &shared.content_id,
                shared.anchor,
                assets,
                configs,
            )
        },
    )
}

pub fn construction_site_visual_spec(
    queries: &ConstructionSiteEntityQueries,
    job_snapshots: &[JobSnapshot],
    entity: Entity,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    queries.construction_sites.extract_descriptor(
        entity,
        |(
            anchor,
            target,
            requirements,
            inventory,
            remaining_work,
            active_builder_limit,
            active_builders,
            settlement,
            profile,
        )| {
            let lifecycle = match ConstructionSiteLifecycle::try_from_components(
                &queries.construction_catalog,
                &target.0,
                requirements,
                inventory,
                *remaining_work,
                active_builder_limit.copied(),
                active_builders.copied(),
            ) {
                Ok(lifecycle) => lifecycle,
                Err(error) => {
                    warn!(
                        target: "construction",
                        ?entity,
                        target = ?target.0,
                        "failed to derive construction lifecycle for placeholder visuals: {error}"
                    );
                    return None;
                }
            };
            let structure = collect_construction_site_view_context(
                &queries.construction_catalog,
                entity,
                target.0.clone(),
                *anchor,
                lifecycle,
            )
            .ok()?;
            let shared = structure.shared();
            let site = structure.construction_site()?;

            construction_site_placeholder_visual_spec(
                profile,
                &queries.construction_catalog,
                ConstructionTarget(shared.content_id.clone()),
                shared.anchor,
                is_blocked_construction_site(
                    entity,
                    settlement.settlement(),
                    site.state,
                    job_snapshots,
                ),
                assets,
                configs,
            )
        },
    )
}

#[cfg(test)]
mod tests;
