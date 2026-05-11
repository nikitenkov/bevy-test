use crate::gameplay::construction::components::ActiveWorkstationWorkers;
use crate::gameplay::construction::lifecycle::{
    ConstructionMaterialProgress, ConstructionOutstandingMaterial, ConstructionSiteLifecycle,
    ConstructionSiteView,
};
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationBuffers, WorkstationWorkbenchQueries,
};
use crate::gameplay::read_model::inspection::{
    ResourceAmountView, WorkstationInputProgressView, WorkstationPassiveProgressView,
    WorkstationWorkbenchInspectionView,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct StructureStorageViewContext {
    pub access: StorageAccess,
    pub capacity: u32,
    pub stored: Inventory,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructureWorkstationViewContext {
    pub capacity: WorkstationCapacity,
    pub active_workers: ActiveWorkstationWorkers,
    pub station_stock: Inventory,
    pub output_buffer: Inventory,
    pub workbenches: Vec<WorkstationWorkbenchInspectionView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructureSharedViewContext {
    pub entity: Entity,
    pub content_id: BuildingContentId,
    pub anchor: GridPosition,
    pub definition: BuildingDefinition,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildingStructureVariantViewContext {
    pub storage: Option<StructureStorageViewContext>,
    pub workstation: Option<StructureWorkstationViewContext>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionSiteStructureVariantViewContext {
    pub state: ConstructionState,
    pub completed_work: u16,
    pub total_work: u16,
    pub remaining_work: u16,
    pub material_progress: Vec<ConstructionMaterialProgress>,
    pub delivered: Inventory,
    pub outstanding: Vec<ConstructionOutstandingMaterial>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StructureViewContext {
    Building {
        shared: StructureSharedViewContext,
        building: BuildingStructureVariantViewContext,
    },
    ConstructionSite {
        shared: StructureSharedViewContext,
        site: ConstructionSiteStructureVariantViewContext,
    },
}

impl StructureViewContext {
    pub const fn shared(&self) -> &StructureSharedViewContext {
        match self {
            Self::Building { shared, .. } | Self::ConstructionSite { shared, .. } => shared,
        }
    }

    pub const fn building(&self) -> Option<&BuildingStructureVariantViewContext> {
        match self {
            Self::Building { building, .. } => Some(building),
            Self::ConstructionSite { .. } => None,
        }
    }

    pub const fn construction_site(&self) -> Option<&ConstructionSiteStructureVariantViewContext> {
        match self {
            Self::Building { .. } => None,
            Self::ConstructionSite { site, .. } => Some(site),
        }
    }

    pub fn entity(&self) -> Entity {
        self.shared().entity
    }

    pub fn content_id(&self) -> &BuildingContentId {
        &self.shared().content_id
    }

    pub fn anchor(&self) -> GridPosition {
        self.shared().anchor
    }

    pub fn definition(&self) -> &BuildingDefinition {
        &self.shared().definition
    }

    pub fn kind(&self) -> &BuildingContentId {
        &self.shared().content_id
    }
}

pub struct BuildingViewComponents<'a> {
    pub inventory: Option<&'a Inventory>,
    pub storage_capacity: Option<&'a PublicStorageCapacity>,
    pub storage_access: Option<&'a StorageAccess>,
    pub workstation_capacity: Option<&'a WorkstationCapacity>,
    pub workstation_buffers: Option<WorkstationBuffers>,
    pub active_workers: Option<&'a ActiveWorkstationWorkers>,
}

// SystemParam types wrap query bundles used to assemble read-only structure views.
#[derive(SystemParam)]
pub struct StructureViewQueries<'w, 's> {
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    recipe_catalog: Option<Res<'w, RecipeCatalog>>,
    construction_site_snapshots: ConstructionSiteSnapshotCollector<'w, 's>,
    building_query: Query<
        'w,
        's,
        (
            &'static Building,
            &'static GridPosition,
            Option<&'static Inventory>,
            Option<&'static PublicStorageCapacity>,
            Option<&'static StorageAccess>,
            Option<&'static WorkstationCapacity>,
            Option<&'static WorkstationBufferEntities>,
            Option<&'static ActiveWorkstationWorkers>,
        ),
        Without<ConstructionRuntimeIssues>,
    >,
    inventories: Query<'w, 's, &'static Inventory>,
    workstation_workbenches: WorkstationWorkbenchQueries<'w, 's>,
}

impl StructureViewQueries<'_, '_> {
    pub fn collect_structure_view_context(&self, entity: Entity) -> Option<StructureViewContext> {
        if let Ok((
            building,
            anchor,
            inventory,
            storage_capacity,
            storage_access,
            workstation_capacity,
            workstation_buffer_entities,
            active_workers,
        )) = self.building_query.get(entity)
        {
            let workstation_buffers = workstation_buffer_entities
                .and_then(|buffer_entities| buffer_entities.snapshot(&self.inventories));
            let catalog = self.construction_catalog.as_deref()?;
            let content_id = building.content_id().clone();
            let building_components = BuildingViewComponents {
                inventory,
                storage_capacity,
                storage_access,
                workstation_capacity,
                workstation_buffers,
                active_workers,
            };
            return if let Some(recipe_catalog) = self.recipe_catalog.as_deref() {
                collect_building_view_context_with_workbenches(
                    catalog,
                    recipe_catalog,
                    &self.workstation_workbenches,
                    entity,
                    content_id,
                    *anchor,
                    building_components,
                )
                .ok()
            } else {
                collect_building_view_context(
                    catalog,
                    entity,
                    content_id,
                    *anchor,
                    building_components,
                )
                .ok()
            };
        }

        let construction_catalog = self.construction_catalog.as_deref()?;
        let snapshot = match self.construction_site_snapshots.try_snapshot(entity) {
            Ok(snapshot) => snapshot?,
            Err(ConstructionSiteSnapshotError::RuntimeIssue { .. }) => return None,
            Err(ConstructionSiteSnapshotError::IncompleteSite {
                missing_components, ..
            }) => {
                warn!(
                    target: "construction",
                    ?entity,
                    "failed to collect structure view construction snapshot because runtime components are missing: {missing_components:?}"
                );
                return None;
            }
            Err(ConstructionSiteSnapshotError::InvalidSite { error, .. }) => {
                warn!(
                    target: "construction",
                    ?entity,
                    "failed to collect structure view construction snapshot: {error}"
                );
                return None;
            }
        };
        let anchor = snapshot.position?;
        let content_id = snapshot.target.clone();
        collect_construction_site_view_context(
            construction_catalog,
            entity,
            content_id,
            anchor,
            snapshot.lifecycle(),
        )
        .ok()
    }
}

pub fn collect_building_view_context<'a>(
    construction_catalog: &ConstructionCatalog,
    entity: Entity,
    content_id: BuildingContentId,
    anchor: GridPosition,
    components: BuildingViewComponents<'a>,
) -> Result<StructureViewContext, ConstructionContentError> {
    Ok(collect_building_view_context_from_catalog(
        entity,
        content_id.clone(),
        construction_catalog
            .lookup_definition(&content_id)
            .map_err(ConstructionContentError::from)?,
        anchor,
        components,
        Vec::new(),
    ))
}

fn collect_building_view_context_with_workbenches<'a>(
    construction_catalog: &ConstructionCatalog,
    recipe_catalog: &RecipeCatalog,
    workstation_workbenches: &WorkstationWorkbenchQueries<'_, '_>,
    entity: Entity,
    content_id: BuildingContentId,
    anchor: GridPosition,
    components: BuildingViewComponents<'a>,
) -> Result<StructureViewContext, ConstructionContentError> {
    let workbenches = collect_structure_workbench_views(
        recipe_catalog,
        entity,
        components.workstation_capacity.copied(),
        components.workstation_buffers.as_ref(),
        workstation_workbenches,
    );
    Ok(collect_building_view_context_from_catalog(
        entity,
        content_id.clone(),
        construction_catalog
            .lookup_definition(&content_id)
            .map_err(ConstructionContentError::from)?,
        anchor,
        components,
        workbenches,
    ))
}

fn collect_building_view_context_from_catalog(
    entity: Entity,
    content_id: BuildingContentId,
    definition: &BuildingDefinition,
    anchor: GridPosition,
    components: BuildingViewComponents<'_>,
    workbenches: Vec<WorkstationWorkbenchInspectionView>,
) -> StructureViewContext {
    StructureViewContext::Building {
        shared: collect_structure_shared_view_context(entity, content_id, anchor, definition),
        building: BuildingStructureVariantViewContext {
            storage: collect_structure_storage_view_context(
                components.inventory,
                components.storage_capacity,
                components.storage_access,
            ),
            workstation: collect_structure_workstation_view_context(
                components.workstation_capacity,
                components.workstation_buffers.as_ref(),
                components.active_workers,
                workbenches,
            ),
        },
    }
}

pub fn collect_construction_site_view_context<'a>(
    construction_catalog: &ConstructionCatalog,
    entity: Entity,
    target: BuildingContentId,
    anchor: GridPosition,
    lifecycle: ConstructionSiteLifecycle<'a>,
) -> Result<StructureViewContext, ConstructionContentError> {
    Ok(collect_construction_site_view_context_from_catalog(
        entity,
        target.clone(),
        construction_catalog
            .lookup_definition(&target)
            .map_err(ConstructionContentError::from)?,
        anchor,
        lifecycle,
    ))
}

fn collect_construction_site_view_context_from_catalog(
    entity: Entity,
    content_id: BuildingContentId,
    definition: &BuildingDefinition,
    anchor: GridPosition,
    lifecycle: ConstructionSiteLifecycle<'_>,
) -> StructureViewContext {
    StructureViewContext::ConstructionSite {
        shared: collect_structure_shared_view_context(entity, content_id, anchor, definition),
        site: ConstructionSiteStructureVariantViewContext {
            state: lifecycle.state(),
            completed_work: lifecycle.completed_work(),
            total_work: lifecycle.total_work(),
            remaining_work: lifecycle.remaining_work().0,
            material_progress: lifecycle.material_progress().collect(),
            delivered: lifecycle.inventory().clone(),
            outstanding: lifecycle.outstanding_materials().collect(),
        },
    }
}

fn collect_structure_shared_view_context(
    entity: Entity,
    content_id: BuildingContentId,
    anchor: GridPosition,
    definition: &BuildingDefinition,
) -> StructureSharedViewContext {
    StructureSharedViewContext {
        entity,
        content_id,
        anchor,
        definition: definition.clone(),
    }
}

fn collect_structure_storage_view_context(
    inventory: Option<&Inventory>,
    capacity: Option<&PublicStorageCapacity>,
    access: Option<&StorageAccess>,
) -> Option<StructureStorageViewContext> {
    match (inventory, capacity) {
        (Some(stored), Some(cap)) => Some(StructureStorageViewContext {
            access: access.copied().unwrap_or(StorageAccess::Public),
            capacity: cap.0,
            stored: stored.clone(),
        }),
        _ => None,
    }
}

fn collect_structure_workstation_view_context(
    capacity: Option<&WorkstationCapacity>,
    buffers: Option<&WorkstationBuffers>,
    active_workers: Option<&ActiveWorkstationWorkers>,
    workbenches: Vec<WorkstationWorkbenchInspectionView>,
) -> Option<StructureWorkstationViewContext> {
    match (capacity, buffers) {
        (Some(cap), Some(bufs)) => Some(StructureWorkstationViewContext {
            capacity: *cap,
            active_workers: active_workers.copied().unwrap_or_default(),
            station_stock: bufs.input().clone(),
            output_buffer: bufs.output().clone(),
            workbenches,
        }),
        _ => None,
    }
}

fn collect_structure_workbench_views(
    recipe_catalog: &RecipeCatalog,
    workstation: Entity,
    capacity: Option<WorkstationCapacity>,
    buffers: Option<&WorkstationBuffers>,
    workstation_workbenches: &WorkstationWorkbenchQueries<'_, '_>,
) -> Vec<WorkstationWorkbenchInspectionView> {
    let Some(capacity) = capacity else {
        return Vec::new();
    };
    let Some(buffers) = buffers else {
        return Vec::new();
    };
    let mut remaining_ready_to_unload_capacity = capacity
        .output_buffer_capacity
        .saturating_sub(buffers.output().total_amount());
    workstation_workbenches
        .snapshots(workstation)
        .unwrap_or_default()
        .into_iter()
        .filter(|workbench| {
            workbench.assignment.is_some()
                || !workbench.inventory.is_empty()
                || !workbench.lifecycle.is_unassigned()
        })
        .map(|workbench| {
            let recipe_label = workbench.assignment.map(|assignment| {
                crate::gameplay::crafting::recipe_label(recipe_catalog, assignment.recipe)
                    .to_string()
            });
            let input_progress = workbench
                .assignment
                .filter(|_| {
                    workbench.lifecycle.is_awaiting_inputs()
                        || workbench.lifecycle.is_ready_for_attended_execution()
                })
                .map(|assignment| {
                    recipe_catalog
                        .definition(assignment.recipe)
                        .inputs
                        .iter()
                        .map(|input| WorkstationInputProgressView {
                            resource: input.resource,
                            delivered: workbench.inventory.amount(input.resource),
                            required: input.amount,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let passive_progress = workbench.unattended_process.as_ref().and_then(|process| {
                workbench.lifecycle.is_passive_processing().then_some(
                    WorkstationPassiveProgressView {
                        elapsed: process.timer.accumulated(),
                        required: process.timer.required(),
                    },
                )
            });
            let completed_outputs = collect_structure_completed_workbench_outputs(&workbench);
            let output_blocked = if workbench.lifecycle.is_ready_to_unload() {
                let required_capacity = completed_outputs.iter().map(|output| output.amount).sum();
                if required_capacity > remaining_ready_to_unload_capacity {
                    required_capacity > 0
                } else {
                    remaining_ready_to_unload_capacity =
                        remaining_ready_to_unload_capacity.saturating_sub(required_capacity);
                    false
                }
            } else {
                false
            };

            WorkstationWorkbenchInspectionView {
                slot: workbench.slot,
                lifecycle: workbench.lifecycle,
                recipe_label,
                input_progress,
                passive_progress,
                completed_outputs,
                output_blocked,
            }
        })
        .collect()
}

fn collect_structure_completed_workbench_outputs(
    workbench: &crate::gameplay::construction::workstation::WorkstationWorkbenchSnapshot,
) -> Vec<ResourceAmountView> {
    if !workbench.lifecycle.is_ready_to_unload() {
        return Vec::new();
    }
    if !workbench.inventory.is_empty() {
        return workbench
            .inventory
            .iter()
            .map(|(resource, amount)| ResourceAmountView { resource, amount })
            .collect();
    }
    workbench
        .unattended_process
        .as_ref()
        .map(|process| {
            process
                .expected_outputs()
                .iter()
                .map(|amount| ResourceAmountView {
                    resource: amount.resource,
                    amount: amount.amount,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::building_requirements;
    use crate::gameplay::construction::components::{ActiveBuilderLimit, ActiveBuilders};

    fn sticks() -> ResourceId {
        test_id("sticks")
    }

    fn inventory_with(resources: &[(ResourceId, u32)]) -> Inventory {
        let mut inventory = Inventory::default();
        for (resource, amount) in resources {
            inventory.add_stable(*resource, *amount);
        }
        inventory
    }

    #[test]
    fn collect_building_view_assembles_storage_without_world() {
        let entity = Entity::from_raw_u32(1).unwrap();
        let inventory = inventory_with(&[(sticks(), 5)]);
        let capacity = PublicStorageCapacity(16);
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();

        let ctx = collect_building_view_context(
            &construction_catalog,
            entity,
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 4),
            BuildingViewComponents {
                inventory: Some(&inventory),
                storage_capacity: Some(&capacity),
                storage_access: None,
                workstation_capacity: None,
                workstation_buffers: None,
                active_workers: None,
            },
        )
        .expect("known building ids should assemble a structure view");

        let shared = ctx.shared();
        assert_eq!(shared.entity, entity);
        assert_eq!(shared.content_id.as_str(), "hut");
        assert_eq!(shared.anchor, GridPosition::new(3, 4));
        assert_eq!(
            shared.content_id,
            crate::gameplay::construction::prelude::BuildingContentId::from("hut")
        );

        let building = ctx.building().unwrap();
        assert!(building.workstation.is_none());
        let storage = building.storage.as_ref().unwrap();
        assert_eq!(storage.capacity, 16);
        assert_eq!(storage.access, StorageAccess::Public);
        assert_eq!(storage.stored.amount(sticks()), 5);
    }

    #[test]
    fn collect_construction_site_view_assembles_from_lifecycle_without_world() {
        let entity = Entity::from_raw_u32(2).unwrap();
        let inventory = inventory_with(&[(test_id("sticks"), 6)]);
        let requirements = building_requirements(
            &crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
        );
        let lifecycle = ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &inventory,
            RemainingConstructionWork(29),
            ActiveBuilderLimit(1),
            ActiveBuilders(0),
        );
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();

        let ctx = collect_construction_site_view_context(
            &construction_catalog,
            entity,
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(5, 6),
            lifecycle,
        )
        .expect("known construction targets should assemble a structure view");

        let shared = ctx.shared();
        assert_eq!(shared.entity, entity);
        assert_eq!(shared.content_id.as_str(), "campfire");
        assert_eq!(shared.anchor, GridPosition::new(5, 6));
        assert_eq!(
            shared.content_id,
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire")
        );

        let site = ctx.construction_site().unwrap();
        assert_eq!(site.total_work, 35);
        assert_eq!(site.completed_work, 6);
        assert_eq!(site.remaining_work, 29);
        assert_eq!(site.state, ConstructionState::Planned);
    }

    #[test]
    fn collect_building_view_context_returns_explicit_errors_for_unknown_content() {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();

        let error = collect_building_view_context(
            &construction_catalog,
            Entity::from_raw_u32(3).unwrap(),
            crate::gameplay::construction::prelude::BuildingContentId::from("bogus_building"),
            GridPosition::new(1, 2),
            BuildingViewComponents {
                inventory: None,
                storage_capacity: None,
                storage_access: None,
                workstation_capacity: None,
                workstation_buffers: None,
                active_workers: None,
            },
        )
        .unwrap_err();

        assert_eq!(
            error,
            ConstructionContentError::UnknownBuilding {
                content_id: crate::gameplay::construction::prelude::BuildingContentId::from(
                    "bogus_building",
                ),
            }
        );
    }
}
