use bevy::{ecs::system::SystemParam, prelude::ChildOf};

use crate::gameplay::catalog::{ProductionSupportActivityRegistry, ProductionSupportDemandSource};
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationBuffers, WorkstationWorkbenchAssignment,
    WorkstationWorkbenchLifecycle, WorkstationWorkbenchSlot, WorkstationWorkbenchSnapshot,
};
use crate::gameplay::crafting::WorkstationRecipeExecutionMode;
use crate::gameplay::economy::ProductionSupportPosture;
use crate::gameplay::jobs::PORTABLE_RECIPE_SMALL_DEFICIT_THRESHOLD;
use crate::gameplay::read_model::diagnostics::economy::{
    EconomyDiagnosticsQueries, collect_resource_source_availability, find_source_status,
    storage_constraint,
};
use crate::gameplay::settlement::FoodAvailabilityWorkstationSnapshot;

use super::*;

const SUPPORT_TOOL_IN_STORAGE_TEXT: &str = "support tool in storage";
const HANDCRAFT_READY_TEXT: &str = "handcraft ready";
const CRAFTING_READY_TEXT: &str = "crafting ready";
const HUT_UNDER_CONSTRUCTION_HANDCRAFT_READY_TEXT: &str = "hut under construction; handcraft ready";

#[derive(Debug, Clone)]
struct RecipeStatusContext {
    storage: RecipeStorageStatus,
    structure_availability: StructureAvailability,
    execution: RecipeExecutionStatus,
    accessible_output: u32,
    input: RecipeInputStatus,
    lacks_recipe_capable_workers: bool,
    portable_execution_posture: PortableExecutionPosture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecipeStorageStatus {
    Available,
    Blocked(StorageConstraint),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecipeExecutionStatus {
    Idle,
    Active {
        context: RecipeExecutionContext,
        blocker: Option<JobBlocker>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecipeInputStatus {
    Ready,
    Missing {
        resource: ResourceId,
        availability: ResourceSourceAvailabilityView,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PortableExecutionPosture {
    Unsupported,
    PreferPortable,
    PreferWorkstation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnattendedWorkbenchStatus {
    NoUnattendedSlot,
    AwaitingInputs,
    PassiveProcessing,
    ReadyToUnload,
    UnloadOutputBlocked,
}

#[derive(Debug, Clone)]
struct RecipeStatusPolicy {
    recipe: crate::gameplay::crafting::RecipeId,
    output_resource: ResourceId,
    required_building_id: Option<String>,
    posture: Option<ProductionSupportPosture>,
    progress_label: String,
}

impl RecipeStatusPolicy {
    fn for_resource(
        resource_catalog: &ResourceCatalog,
        recipe_catalog: &RecipeCatalog,
        output_resource: ResourceId,
    ) -> Option<Self> {
        let support = resource_catalog.production_support(output_resource)?;

        Some(Self {
            recipe: support.resolve_recipe(recipe_catalog).ok()?,
            output_resource,
            required_building_id: support.required_building_id.clone(),
            posture: support.posture.clone(),
            progress_label: support.progress_label.clone(),
        })
    }
}

#[derive(SystemParam)]
pub struct RecipeStatusQueries<'w, 's> {
    pub economy: EconomyDiagnosticsQueries<'w, 's>,
    activity_registry: Option<Res<'w, ProductionSupportActivityRegistry>>,
    recipe_catalog: Res<'w, RecipeCatalog>,
    storage_summaries: Query<'w, 's, &'static SettlementStorageSummary>,
    resource_targets: Query<'w, 's, &'static SettlementResourceTargets>,
    unlocks: Query<'w, 's, &'static SettlementUnlockState>,
    citizens: Query<
        'w,
        's,
        (
            &'static BelongsToSettlement,
            &'static LifeState,
            &'static CitizenCapabilities,
            &'static Inventory,
        ),
        With<Citizen>,
    >,
    workstation_buildings: Query<
        'w,
        's,
        (
            Entity,
            &'static BelongsToSettlement,
            &'static Building,
            &'static WorkstationCapacity,
            &'static WorkstationBufferEntities,
            Option<&'static ConstructionState>,
        ),
    >,
    workbench_states: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            &'static WorkstationWorkbenchLifecycle,
            Option<&'static WorkstationWorkbenchAssignment>,
            &'static Inventory,
            &'static WorkstationWorkbenchSlot,
        ),
        With<WorkstationWorkbenchSlot>,
    >,
    inventories: Query<'w, 's, &'static Inventory>,
}

pub fn production_support_status(
    queries: &RecipeStatusQueries,
    settlement: Entity,
    public_storage: PublicStorageState,
    source_mix: &[(ResourceId, ResourceSourceStatus)],
    resource: ResourceId,
) -> Option<RecipeSupportStatus> {
    let policy = RecipeStatusPolicy::for_resource(
        queries.economy.resource_catalog(),
        &queries.recipe_catalog,
        resource,
    )?;

    Some(queries.collect_recipe_support_status(settlement, public_storage, source_mix, policy))
}

fn recipe_output_ready_text(posture: Option<(&ProductionSupportPosture, u32)>) -> String {
    match posture {
        Some((posture, count)) if count > 0 => posture.output_ready_text.clone(),
        _ => SUPPORT_TOOL_IN_STORAGE_TEXT.to_string(),
    }
}

fn ready_text_without_structure(
    availability: StructureAvailability,
    posture: Option<(&ProductionSupportPosture, u32)>,
) -> Option<String> {
    match availability {
        StructureAvailability::Missing => Some(match posture {
            Some((posture, count)) if count > 0 => posture.portable_ready_text.clone(),
            _ => HANDCRAFT_READY_TEXT.to_string(),
        }),
        StructureAvailability::SiteOnly => {
            Some(HUT_UNDER_CONSTRUCTION_HANDCRAFT_READY_TEXT.to_string())
        }
        StructureAvailability::NotRequired | StructureAvailability::Built => None,
    }
}

fn resolve_required_building(building_id: &str) -> BuildingContentId {
    BuildingContentId::from(building_id)
}

fn unattended_recipe_support_label(status: UnattendedWorkbenchStatus) -> String {
    match status {
        UnattendedWorkbenchStatus::NoUnattendedSlot => "unattended slots full".to_string(),
        UnattendedWorkbenchStatus::AwaitingInputs => "awaiting rack inputs".to_string(),
        UnattendedWorkbenchStatus::PassiveProcessing => "drying in progress".to_string(),
        UnattendedWorkbenchStatus::ReadyToUnload => "ready to unload".to_string(),
        UnattendedWorkbenchStatus::UnloadOutputBlocked => "rack output blocked".to_string(),
    }
}

impl RecipeStatusQueries<'_, '_> {
    pub fn settlement_unlock_state(&self, settlement: Entity) -> Option<&SettlementUnlockState> {
        self.unlocks.get(settlement).ok()
    }

    pub fn recipe_catalog(&self) -> &RecipeCatalog {
        &self.recipe_catalog
    }

    pub fn food_availability_workstations(
        &self,
        settlement: Entity,
        reserved_output: &HashMap<Entity, BTreeMap<ResourceId, u32>>,
    ) -> Vec<FoodAvailabilityWorkstationSnapshot> {
        self.workstation_buildings
            .iter()
            .filter_map(
                |(
                    building_entity,
                    belongs_to,
                    _building,
                    _capacity,
                    buffers,
                    construction_state,
                )| {
                    if belongs_to.settlement() != settlement
                        || construction_state
                            .is_some_and(|state| *state != ConstructionState::Completed)
                    {
                        return None;
                    }

                    let input = self.inventories.get(buffers.input()).ok()?.clone();
                    let output = self.inventories.get(buffers.output()).ok()?.clone();
                    let workbenches = self
                        .workbench_states
                        .iter()
                        .filter_map(|(entity, parent, lifecycle, assignment, inventory, slot)| {
                            (parent.parent() == building_entity).then_some(
                                WorkstationWorkbenchSnapshot {
                                    entity,
                                    slot: slot.index(),
                                    lifecycle: *lifecycle,
                                    assignment: assignment.copied(),
                                    inventory: inventory.clone(),
                                    unattended_process: None,
                                },
                            )
                        })
                        .collect();

                    Some(FoodAvailabilityWorkstationSnapshot {
                        buffers: WorkstationBuffers::new(input, output),
                        reserved_output: reserved_output
                            .get(&buffers.output())
                            .cloned()
                            .unwrap_or_default(),
                        workbenches,
                    })
                },
            )
            .collect()
    }

    pub fn missing_recipe_input_status(
        &self,
        settlement: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
        public_storage: PublicStorageState,
        source_mix: &[(ResourceId, ResourceSourceStatus)],
    ) -> Option<(ResourceId, ResourceSourceAvailabilityView)> {
        let summary = self.storage_summaries.get(settlement).ok()?;
        let recipe = recipe_definition(&self.recipe_catalog, recipe)?;

        for input in recipe.inputs {
            let owned = summary
                .get(input.resource)
                .map_or(0, |resource_summary| resource_summary.total_owned);
            if owned >= input.amount {
                continue;
            }

            let input_status = collect_resource_source_availability(
                input.resource,
                public_storage,
                find_source_status(source_mix, input.resource),
            );
            return Some((input.resource, input_status));
        }

        None
    }

    pub fn portable_recipe_preferred_now(
        &self,
        settlement: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
    ) -> bool {
        let Some(definition) = recipe_definition(&self.recipe_catalog, recipe) else {
            return false;
        };
        if !definition.supports_execution_context(RecipeExecutionContext::Portable) {
            return false;
        }

        let resource_targets = self.resource_targets.get(settlement).ok();
        let summary = self.storage_summaries.get(settlement).ok();
        let target_deficit = definition
            .outputs
            .iter()
            .map(|output| {
                let target = resource_targets
                    .as_ref()
                    .and_then(|targets| targets.get(output.resource))
                    .unwrap_or_default();
                let owned = summary
                    .as_ref()
                    .and_then(|summary| summary.get(output.resource))
                    .map_or(0, |resource_summary| resource_summary.total_owned);
                target.saturating_sub(owned)
            })
            .max()
            .unwrap_or_default();

        if target_deficit == 0 {
            return false;
        }

        target_deficit <= PORTABLE_RECIPE_SMALL_DEFICIT_THRESHOLD
            || self.settlement_has_carried_recipe_inputs(settlement, definition)
    }

    pub fn settlement_has_carried_recipe_inputs(
        &self,
        settlement: Entity,
        recipe: &crate::gameplay::crafting::RecipeDefinition,
    ) -> bool {
        self.citizens
            .iter()
            .any(|(belongs_to, life_state, _capabilities, inventory)| {
                belongs_to.settlement() == settlement
                    && *life_state == LifeState::Alive
                    && recipe
                        .inputs
                        .iter()
                        .all(|input| inventory.amount(input.resource) >= input.amount)
            })
    }

    pub fn settlement_lacks_recipe_capable_workers(&self, settlement: Entity) -> bool {
        let mut has_alive_citizen = false;

        for (belongs_to, life_state, capabilities, _inventory) in self.citizens.iter() {
            if belongs_to.settlement() != settlement || *life_state != LifeState::Alive {
                continue;
            }

            has_alive_citizen = true;
            if capabilities.can_execute_recipes {
                return false;
            }
        }

        has_alive_citizen
    }

    fn portable_execution_posture(
        &self,
        settlement: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
    ) -> PortableExecutionPosture {
        let Some(definition) = recipe_definition(&self.recipe_catalog, recipe) else {
            return PortableExecutionPosture::Unsupported;
        };
        if !definition.supports_execution_context(RecipeExecutionContext::Portable) {
            return PortableExecutionPosture::Unsupported;
        }

        if self.portable_recipe_preferred_now(settlement, recipe) {
            PortableExecutionPosture::PreferPortable
        } else {
            PortableExecutionPosture::PreferWorkstation
        }
    }

    fn collect_recipe_status_context(
        &self,
        settlement: Entity,
        policy: &RecipeStatusPolicy,
        public_storage: PublicStorageState,
        source_mix: &[(ResourceId, ResourceSourceStatus)],
    ) -> RecipeStatusContext {
        RecipeStatusContext {
            storage: storage_constraint(public_storage)
                .map_or(RecipeStorageStatus::Available, RecipeStorageStatus::Blocked),
            structure_availability: policy.required_building_id.as_deref().map_or(
                StructureAvailability::NotRequired,
                |building_id| {
                    self.economy.settlement_structure_availability(
                        settlement,
                        resolve_required_building(building_id),
                    )
                },
            ),
            execution: self
                .economy
                .active_recipe_execution_status(settlement, policy.recipe)
                .map_or(RecipeExecutionStatus::Idle, |(context, blocker)| {
                    RecipeExecutionStatus::Active { context, blocker }
                }),
            accessible_output: self
                .economy
                .fetchable_public_resource_amount(settlement, policy.output_resource),
            input: self
                .missing_recipe_input_status(settlement, policy.recipe, public_storage, source_mix)
                .map_or(RecipeInputStatus::Ready, |(resource, availability)| {
                    RecipeInputStatus::Missing {
                        resource,
                        availability,
                    }
                }),
            lacks_recipe_capable_workers: self.settlement_lacks_recipe_capable_workers(settlement),
            portable_execution_posture: self.portable_execution_posture(settlement, policy.recipe),
        }
    }

    fn unattended_workbench_status(
        &self,
        settlement: Entity,
        recipe: crate::gameplay::crafting::RecipeId,
        required_building_id: Option<&str>,
    ) -> Option<UnattendedWorkbenchStatus> {
        let definition = recipe_definition(&self.recipe_catalog, recipe)?;
        if definition.workstation_execution_mode() != WorkstationRecipeExecutionMode::Unattended {
            return None;
        }
        let required_building = resolve_required_building(required_building_id?);
        let expected_output_units: u32 =
            definition.outputs.iter().map(|output| output.amount).sum();

        let mut has_workstation = false;
        let mut has_unassigned_slot = false;
        let mut saw_awaiting_inputs = false;
        let mut saw_passive_processing = false;
        let mut saw_ready_to_unload = false;
        let mut saw_unload_output_blocked = false;

        for (building_entity, belongs_to, building, capacity, buffers, construction_state) in
            self.workstation_buildings.iter()
        {
            if belongs_to.settlement() != settlement
                || building.content_id() != &required_building
                || construction_state.is_some_and(|state| *state != ConstructionState::Completed)
            {
                continue;
            }

            has_workstation = true;
            let output_amount = self
                .inventories
                .get(buffers.output())
                .map_or(0, Inventory::total_amount);
            let remaining_output_space = capacity
                .output_buffer_capacity
                .saturating_sub(output_amount);
            let mut occupied_slots = 0usize;

            for (_workbench, parent, lifecycle, assignment, inventory, _slot) in
                self.workbench_states.iter()
            {
                if parent.parent() != building_entity {
                    continue;
                }
                if *lifecycle == WorkstationWorkbenchLifecycle::Unassigned {
                    has_unassigned_slot = true;
                    continue;
                }

                occupied_slots += 1;
                if assignment.is_none_or(|assignment| assignment.recipe != recipe) {
                    continue;
                }

                if lifecycle.is_awaiting_inputs() {
                    saw_awaiting_inputs = true;
                    continue;
                }
                if lifecycle.is_ready_to_unload() {
                    let required_output_space = inventory.total_amount().max(expected_output_units);
                    if required_output_space <= remaining_output_space {
                        saw_ready_to_unload = true;
                    } else {
                        saw_unload_output_blocked = true;
                    }
                    continue;
                }
                if lifecycle.is_passive_processing() {
                    saw_passive_processing = true;
                }
            }

            if occupied_slots < usize::from(capacity.workbench_slots) {
                has_unassigned_slot = true;
            }
        }

        if saw_awaiting_inputs {
            Some(UnattendedWorkbenchStatus::AwaitingInputs)
        } else if saw_ready_to_unload {
            Some(UnattendedWorkbenchStatus::ReadyToUnload)
        } else if saw_unload_output_blocked {
            Some(UnattendedWorkbenchStatus::UnloadOutputBlocked)
        } else if saw_passive_processing {
            Some(UnattendedWorkbenchStatus::PassiveProcessing)
        } else if has_workstation && !has_unassigned_slot {
            Some(UnattendedWorkbenchStatus::NoUnattendedSlot)
        } else {
            None
        }
    }

    fn posture_activity_count(&self, posture: ProductionSupportPosture) -> u32 {
        self.activity_registry
            .as_deref()
            .and_then(|registry| registry.demand_source(posture.activity))
            .map_or(0, |source| match source {
                ProductionSupportDemandSource::ResourceNodeRole(role) => {
                    self.economy.resource_node_count_by_role(role)
                }
                ProductionSupportDemandSource::HuntableFauna => self.economy.huntable_fauna_count(),
            })
    }

    fn collect_recipe_support_status(
        &self,
        settlement: Entity,
        public_storage: PublicStorageState,
        source_mix: &[(ResourceId, ResourceSourceStatus)],
        policy: RecipeStatusPolicy,
    ) -> RecipeSupportStatus {
        let status =
            self.collect_recipe_status_context(settlement, &policy, public_storage, source_mix);

        if let RecipeStorageStatus::Blocked(constraint) = status.storage {
            return RecipeSupportStatus::StorageBlocked(constraint);
        }

        let Some(unlocks) = self.unlocks.get(settlement).ok() else {
            return RecipeSupportStatus::UnlockStateMissing;
        };
        if let Some(requirement) =
            crate::gameplay::read_model::diagnostics::collect_recipe_unlock_requirement(
                &self.recipe_catalog,
                unlocks,
                policy.recipe,
            )
        {
            return RecipeSupportStatus::UnlockRequired(requirement);
        }

        if matches!(
            status.structure_availability,
            StructureAvailability::Missing | StructureAvailability::SiteOnly
        ) && status.portable_execution_posture == PortableExecutionPosture::Unsupported
        {
            return RecipeSupportStatus::StructureRequired {
                building: resolve_required_building(
                    policy.required_building_id.as_deref().unwrap(),
                ),
                availability: status.structure_availability,
            };
        }

        if let RecipeExecutionStatus::Active { context, blocker } = status.execution {
            return RecipeSupportStatus::WorkInProgress {
                execution_context: context,
                label: blocker.map_or_else(
                    || policy.progress_label.clone(),
                    |blocker| {
                        diagnostic_job_blocker_label(blocker, self.economy.resource_catalog())
                    },
                ),
            };
        }

        if let Some(unattended_status) = self.unattended_workbench_status(
            settlement,
            policy.recipe,
            policy.required_building_id.as_deref(),
        ) {
            return RecipeSupportStatus::WorkInProgress {
                execution_context: RecipeExecutionContext::Workstation,
                label: unattended_recipe_support_label(unattended_status),
            };
        }

        let posture = policy
            .posture
            .as_ref()
            .map(|posture| (posture, self.posture_activity_count(posture.clone())));
        if status.accessible_output > 0 {
            return RecipeSupportStatus::OutputReady(recipe_output_ready_text(posture));
        }

        if let RecipeInputStatus::Missing {
            resource,
            availability,
        } = status.input
        {
            return RecipeSupportStatus::MissingInput {
                resource,
                availability,
            };
        }

        if status.lacks_recipe_capable_workers {
            return RecipeSupportStatus::WorkerCapabilityRequired;
        }

        if let Some(ready_text) =
            ready_text_without_structure(status.structure_availability, posture)
            && matches!(
                status.portable_execution_posture,
                PortableExecutionPosture::PreferPortable
                    | PortableExecutionPosture::PreferWorkstation
            )
        {
            return RecipeSupportStatus::Ready(ready_text);
        }

        match posture {
            Some((posture, count)) if count > 0 => {
                RecipeSupportStatus::Ready(match status.portable_execution_posture {
                    PortableExecutionPosture::PreferPortable => posture.portable_ready_text.clone(),
                    PortableExecutionPosture::Unsupported
                    | PortableExecutionPosture::PreferWorkstation => {
                        posture.workstation_ready_text.clone()
                    }
                })
            }
            Some((posture, _)) => {
                RecipeSupportStatus::Ready(match status.portable_execution_posture {
                    PortableExecutionPosture::PreferPortable => HANDCRAFT_READY_TEXT.to_string(),
                    PortableExecutionPosture::Unsupported
                    | PortableExecutionPosture::PreferWorkstation => posture
                        .workstation_inactive_text
                        .clone()
                        .unwrap_or_else(|| CRAFTING_READY_TEXT.to_string()),
                })
            }
            None => RecipeSupportStatus::Ready(match status.portable_execution_posture {
                PortableExecutionPosture::PreferPortable => HANDCRAFT_READY_TEXT.to_string(),
                PortableExecutionPosture::Unsupported
                | PortableExecutionPosture::PreferWorkstation => CRAFTING_READY_TEXT.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unattended_recipe_support_labels_are_concise_and_action_oriented() {
        assert_eq!(
            unattended_recipe_support_label(UnattendedWorkbenchStatus::NoUnattendedSlot),
            "unattended slots full"
        );
        assert_eq!(
            unattended_recipe_support_label(UnattendedWorkbenchStatus::AwaitingInputs),
            "awaiting rack inputs"
        );
        assert_eq!(
            unattended_recipe_support_label(UnattendedWorkbenchStatus::PassiveProcessing),
            "drying in progress"
        );
        assert_eq!(
            unattended_recipe_support_label(UnattendedWorkbenchStatus::ReadyToUnload),
            "ready to unload"
        );
        assert_eq!(
            unattended_recipe_support_label(UnattendedWorkbenchStatus::UnloadOutputBlocked),
            "rack output blocked"
        );
    }
}
