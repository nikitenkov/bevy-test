// Keep the planner logic pure and local to the workstation job family.

use super::*;
use crate::gameplay::construction::components::{
    ActiveWorkstationWorkers, WorkstationStationStockPolicy,
};
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, WorkstationWorkbenchLifecycle, WorkstationWorkbenchSnapshot,
};

mod assignment;

mod demand;
mod priority;

mod routing;
#[cfg(test)]
pub mod test_harness;

#[allow(unused_imports)]
pub use self::assignment::{
    WorkOrderAllocation, WorkOrderAllocationBlocker, WorkOrderAllocationPlan,
    plan_portable_recipe_execution_batches, plan_recipe_execution_batches,
    plan_workstation_input_batches, plan_workstation_work_orders,
};
pub use self::demand::{
    collect_opportunistic_carried_portable_demands, collect_portable_recipe_demands,
    collect_workstation_recipe_demands, derive_target_deficits,
};
pub use self::priority::{
    FoodPipelinePriorityContext, FoodPipelineStage,
    food_pipeline_priority_inputs_for_output_resource, food_pipeline_priority_inputs_for_recipe,
};
pub use self::routing::portable_recipe_routing;
#[cfg(test)]
pub use self::test_harness::TestSettlementPlanningInputBuilder;

pub struct SettlementPlanningInput<'a> {
    pub construction_catalog: &'a ConstructionCatalog,
    pub settlement: Entity,
    pub position: Option<GridPosition>,
    pub summary: &'a SettlementStorageSummary,
    pub resource_targets: &'a SettlementResourceTargets,
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub seed_demand: &'a crate::gameplay::jobs::demand::SeedDemandSnapshot,
    pub labor_priorities: &'a SettlementLaborPriorities,
    pub unlock_state: &'a SettlementUnlockState,
    pub living_population: u32,
    pub living_workers: u32,
    pub has_public_storage: bool,
    pub public_available_capacity: u32,
    pub public_amounts: &'a BTreeMap<ResourceId, u32>,
    pub outstanding_construction: &'a [(Entity, ResourceId, u32)],
    pub construction_sites: &'a [ConstructionPlanningSite],
    pub field_work: &'a crate::gameplay::jobs::SettlementFieldWorkSnapshot,
    pub workstation: &'a SettlementWorkstationSnapshot,
}

pub struct WorkstationPlanningContext<'a> {
    pub construction_catalog: &'a ConstructionCatalog,
    pub settlement: Entity,
    pub unlock_state: &'a SettlementUnlockState,
    pub summary: &'a SettlementStorageSummary,
    pub resource_targets: &'a SettlementResourceTargets,
    pub target_deficits: BTreeMap<ResourceId, u32>,
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub seed_demand: &'a crate::gameplay::jobs::demand::SeedDemandSnapshot,
    pub portable_routing: PortableRecipeRouting,
    pub labor_priority: i32,
    pub has_public_storage: bool,
    pub living_workers: u32,
    pub portable_recipe_workers: u32,
}

#[derive(Clone, Copy)]
pub struct RecipeDemandContext<'a> {
    pub construction_catalog: &'a ConstructionCatalog,
    pub unlock_state: &'a SettlementUnlockState,
    pub summary: &'a SettlementStorageSummary,
    pub resource_targets: &'a SettlementResourceTargets,
    pub target_deficits: &'a BTreeMap<ResourceId, u32>,
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub seed_demand: &'a crate::gameplay::jobs::demand::SeedDemandSnapshot,
    pub portable_routing: &'a PortableRecipeRouting,
}

#[derive(Clone, Copy)]
pub struct PortableRecipeDemandContext<'a> {
    pub unlock_state: &'a SettlementUnlockState,
    pub summary: &'a SettlementStorageSummary,
    pub resource_targets: &'a SettlementResourceTargets,
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub seed_demand: &'a crate::gameplay::jobs::demand::SeedDemandSnapshot,
    pub target_deficits: &'a BTreeMap<ResourceId, u32>,
    pub portable_routing: &'a PortableRecipeRouting,
}

#[derive(Clone, Copy)]
pub struct PortableRoutingContext<'a> {
    pub construction_catalog: &'a ConstructionCatalog,
    pub building_kinds: &'a [BuildingContentId],
    pub unlock_state: &'a SettlementUnlockState,
    pub summary: &'a SettlementStorageSummary,
    pub resource_targets: &'a SettlementResourceTargets,
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub seed_demand: &'a crate::gameplay::jobs::demand::SeedDemandSnapshot,
    pub target_deficits: &'a BTreeMap<ResourceId, u32>,
    pub settlement: Entity,
}

#[derive(Clone, Copy)]
pub struct WorkstationSnapshotContext<'a> {
    pub construction_catalog: &'a ConstructionCatalog,
    pub settlement: Entity,
    pub summary: &'a SettlementStorageSummary,
    pub resource_targets: &'a SettlementResourceTargets,
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub seed_demand: &'a crate::gameplay::jobs::demand::SeedDemandSnapshot,
    pub unlock_state: &'a SettlementUnlockState,
    pub work_category: WorkCategory,
}

impl<'a> SettlementPlanningInput<'a> {
    pub fn labor_priority_for(&self, category: WorkCategory) -> i32 {
        self.labor_priorities.get(category).unwrap_or(1)
    }
}

impl<'a> WorkstationPlanningContext<'a> {
    pub fn build(
        input: &SettlementPlanningInput<'a>,
        citizens: &[CitizenPortableRow<'_>],
        work_category: WorkCategory,
        building_kinds: Vec<BuildingContentId>,
        recipe_catalog: &RecipeCatalog,
    ) -> Self {
        let target_deficits = resource_id_target_deficits(input.summary, input.resource_targets);
        let labor_priority = input.labor_priorities.get(work_category).unwrap_or(1);
        let portable_routing = portable_recipe_routing(
            recipe_catalog,
            citizens,
            PortableRoutingContext {
                construction_catalog: input.construction_catalog,
                building_kinds: &building_kinds,
                unlock_state: input.unlock_state,
                summary: input.summary,
                resource_targets: input.resource_targets,
                food_demand: input.food_demand,
                seed_demand: input.seed_demand,
                target_deficits: &target_deficits,
                settlement: input.settlement,
            },
        );
        let portable_recipe_workers = count_portable_recipe_workers(citizens, input.settlement);

        Self {
            construction_catalog: input.construction_catalog,
            settlement: input.settlement,
            unlock_state: input.unlock_state,
            summary: input.summary,
            resource_targets: input.resource_targets,
            target_deficits,
            food_demand: input.food_demand,
            seed_demand: input.seed_demand,
            portable_routing,
            labor_priority,
            has_public_storage: input.has_public_storage,
            living_workers: input.living_workers,
            portable_recipe_workers,
        }
    }
}

fn unlocked_workstation_recipes(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
    building_kind: &BuildingContentId,
    unlock_state: &SettlementUnlockState,
) -> std::vec::IntoIter<(RecipeId, &'static RecipeDefinition)> {
    recipes_for_workstation(recipe_catalog, construction_catalog, building_kind)
        .filter(move |(recipe, _)| is_recipe_unlocked(recipe_catalog, unlock_state, *recipe))
        .collect::<Vec<_>>()
        .into_iter()
}

fn unlocked_portable_recipes(
    recipe_catalog: &RecipeCatalog,
    unlock_state: &SettlementUnlockState,
) -> std::vec::IntoIter<(RecipeId, &'static RecipeDefinition)> {
    recipe_catalog
        .entries()
        .filter(move |recipe| {
            is_recipe_unlocked(recipe_catalog, unlock_state, recipe.0)
                && recipe
                    .1
                    .supports_execution_context(RecipeExecutionContext::Portable)
        })
        .collect::<Vec<_>>()
        .into_iter()
}

fn building_supports_recipe(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
    building_kind: &BuildingContentId,
    recipe: RecipeId,
) -> bool {
    workstation_supports_recipe(recipe_catalog, construction_catalog, building_kind, recipe)
}

fn settlement_has_workstation_for_recipe_in_buildings(
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
    building_kinds: &[BuildingContentId],
    recipe: RecipeId,
) -> bool {
    building_kinds.iter().any(|building_kind| {
        building_supports_recipe(recipe_catalog, construction_catalog, building_kind, recipe)
    })
}

fn sort_recipe_demands_by_coverage(demands: &mut [WorkstationRecipeDemand<'static>]) {
    demands.sort_by(|left, right| {
        compare_recipe_coverage(*left, *right)
            .then_with(|| left.coverage_target.cmp(&right.coverage_target))
            .then_with(|| right.target_deficit.cmp(&left.target_deficit))
    });
}

fn recipe_output_coverage(
    recipe: &RecipeDefinition,
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
) -> Option<(u32, u32)> {
    recipe
        .outputs
        .iter()
        .filter_map(|output| {
            let target = resource_targets.get(output.resource)?;
            (target > 0).then(|| {
                let owned = summary
                    .get(output.resource)
                    .map(|resource_summary| resource_summary.total_owned)
                    .unwrap_or_default()
                    .min(target);
                (owned, target)
            })
        })
        .min_by(|left, right| compare_output_coverage(*left, *right))
}

fn compare_recipe_coverage(
    left: WorkstationRecipeDemand<'static>,
    right: WorkstationRecipeDemand<'static>,
) -> std::cmp::Ordering {
    compare_output_coverage(
        (left.coverage_owned, left.coverage_target),
        (right.coverage_owned, right.coverage_target),
    )
}

fn compare_output_coverage(left: (u32, u32), right: (u32, u32)) -> std::cmp::Ordering {
    let left_scaled = u64::from(left.0) * u64::from(right.1);
    let right_scaled = u64::from(right.0) * u64::from(left.1);
    left_scaled.cmp(&right_scaled)
}

fn recipe_target_deficit(
    recipe: &RecipeDefinition,
    target_deficits: &BTreeMap<ResourceId, u32>,
) -> u32 {
    recipe
        .outputs
        .iter()
        .filter_map(|output| target_deficits.get(&output.resource).copied())
        .max()
        .unwrap_or_default()
}

fn recipe_chain_runs(
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    seed_demand: &crate::gameplay::jobs::demand::SeedDemandSnapshot,
    recipe: RecipeId,
) -> u32 {
    food_demand
        .recipe_runs(recipe)
        .saturating_add(seed_demand.recipe_runs(recipe))
}

fn recipe_planning_target_deficit(
    recipe_key: RecipeId,
    recipe: &RecipeDefinition,
    target_deficits: &BTreeMap<ResourceId, u32>,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    seed_demand: &crate::gameplay::jobs::demand::SeedDemandSnapshot,
) -> u32 {
    let chain_runs = recipe_chain_runs(food_demand, seed_demand, recipe_key);
    if chain_runs > 0 {
        chain_runs
    } else {
        recipe_target_deficit(recipe, target_deficits)
    }
}

fn resource_id_target_deficits(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
) -> BTreeMap<ResourceId, u32> {
    derive_target_deficits(summary, resource_targets)
        .into_iter()
        .collect()
}

fn recipe_batches_needed(
    recipe: &RecipeDefinition,
    target_deficits: &BTreeMap<ResourceId, u32>,
) -> u32 {
    recipe
        .outputs
        .iter()
        .filter_map(|output| {
            target_deficits
                .get(&output.resource)
                .copied()
                .map(|deficit| deficit.div_ceil(output.amount))
        })
        .max()
        .unwrap_or_default()
}

fn recipe_planning_batches_needed(
    recipe_key: RecipeId,
    recipe: &RecipeDefinition,
    target_deficits: &BTreeMap<ResourceId, u32>,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    seed_demand: &crate::gameplay::jobs::demand::SeedDemandSnapshot,
) -> u32 {
    let chain_runs = recipe_chain_runs(food_demand, seed_demand, recipe_key);
    if chain_runs > 0 {
        chain_runs
    } else {
        recipe_batches_needed(recipe, target_deficits)
    }
}

fn recipe_chain_coverage(
    recipe_key: RecipeId,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    seed_demand: &crate::gameplay::jobs::demand::SeedDemandSnapshot,
) -> Option<(u32, u32)> {
    let mut coverage = None;
    if food_demand.recipe_runs(recipe_key) > 0 {
        coverage = food_demand.recipe_coverage(recipe_key);
    }
    if seed_demand.recipe_runs(recipe_key) > 0
        && let Some(seed_coverage) = seed_demand.recipe_coverage(recipe_key)
    {
        coverage = Some(match coverage {
            Some(food_coverage) => (
                food_coverage.0.saturating_add(seed_coverage.0),
                food_coverage.1.saturating_add(seed_coverage.1),
            ),
            None => seed_coverage,
        });
    }

    coverage
}

fn recipe_total_output_units(recipe: &RecipeDefinition) -> u32 {
    recipe.outputs.iter().map(|output| output.amount).sum()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SortedWorkstation {
    pub workstation: Entity,
    pub building_kind: BuildingContentId,
    pub capacity: WorkstationCapacity,
    pub station_stock_policy: WorkstationStationStockPolicy,
    pub active_workers: ActiveWorkstationWorkers,
    pub buffers: WorkstationBuffers,
    pub workbenches: Vec<WorkstationWorkbenchSnapshot>,
    pub name: Option<Name>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkstationPlanningContextData {
    pub target_deficits: BTreeMap<ResourceId, u32>,
    pub portable_routing: PortableRecipeRouting,
    pub portable_recipe_workers: u32,
    pub unattended_execution_workbenches: Vec<UnattendedExecutionWorkbenchState>,
    pub work_category: WorkCategory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnattendedExecutionWorkbenchState {
    pub workstation: Entity,
    pub workbench: Entity,
    pub slot: u8,
    pub recipe: RecipeId,
    pub lifecycle: WorkstationWorkbenchLifecycle,
    pub inventory: Vec<(ResourceId, u32)>,
}

fn count_portable_recipe_workers(citizens: &[CitizenPortableRow<'_>], settlement: Entity) -> u32 {
    citizens
        .iter()
        .filter(
            |(_citizen, belongs_to, life_state, capabilities, _inventory)| {
                belongs_to.settlement() == settlement
                    && **life_state == LifeState::Alive
                    && capabilities.can_execute_recipes
            },
        )
        .count() as u32
}

fn unattended_execution_workbenches(
    recipe_catalog: &RecipeCatalog,
    sorted_workstations: &[SortedWorkstation],
) -> Vec<UnattendedExecutionWorkbenchState> {
    sorted_workstations
        .iter()
        .flat_map(|workstation| {
            workstation.workbenches.iter().filter_map(|workbench| {
                let assignment = workbench.assignment?;
                let recipe = assignment.recipe.definition(recipe_catalog);
                if !matches!(
                    recipe.workstation_execution_mode,
                    crate::gameplay::crafting::WorkstationRecipeExecutionMode::Unattended
                ) || !matches!(
                    workbench.lifecycle,
                    WorkstationWorkbenchLifecycle::Ready
                        | WorkstationWorkbenchLifecycle::PassiveProcessing
                        | WorkstationWorkbenchLifecycle::ReadyToUnload
                ) {
                    return None;
                }
                Some(UnattendedExecutionWorkbenchState {
                    workstation: workstation.workstation,
                    workbench: workbench.entity,
                    slot: workbench.slot,
                    recipe: assignment.recipe,
                    lifecycle: workbench.lifecycle,
                    inventory: workbench.inventory.iter().collect(),
                })
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettlementWorkstationSnapshot {
    pub sorted_workstations: Vec<SortedWorkstation>,
    pub context: WorkstationPlanningContextData,
}

impl SettlementWorkstationSnapshot {
    pub fn build_context_data(
        recipe_catalog: &RecipeCatalog,
        citizens: &[CitizenPortableRow<'_>],
        sorted_workstations: &[SortedWorkstation],
        context: WorkstationSnapshotContext<'_>,
    ) -> WorkstationPlanningContextData {
        let building_kinds: Vec<BuildingContentId> = sorted_workstations
            .iter()
            .map(|workstation| workstation.building_kind.clone())
            .collect();
        let target_deficits =
            resource_id_target_deficits(context.summary, context.resource_targets);
        let portable_routing = portable_recipe_routing(
            recipe_catalog,
            citizens,
            PortableRoutingContext {
                construction_catalog: context.construction_catalog,
                building_kinds: &building_kinds,
                unlock_state: context.unlock_state,
                summary: context.summary,
                resource_targets: context.resource_targets,
                food_demand: context.food_demand,
                seed_demand: context.seed_demand,
                target_deficits: &target_deficits,
                settlement: context.settlement,
            },
        );
        let portable_recipe_workers = count_portable_recipe_workers(citizens, context.settlement);

        WorkstationPlanningContextData {
            target_deficits,
            portable_routing,
            portable_recipe_workers,
            unattended_execution_workbenches: unattended_execution_workbenches(
                recipe_catalog,
                sorted_workstations,
            ),
            work_category: context.work_category,
        }
    }

    pub fn new(
        recipe_catalog: &RecipeCatalog,
        citizens: &[CitizenPortableRow<'_>],
        sorted_workstations: Vec<SortedWorkstation>,
        context: WorkstationSnapshotContext<'_>,
    ) -> Self {
        let context =
            Self::build_context_data(recipe_catalog, citizens, &sorted_workstations, context);

        Self {
            sorted_workstations,
            context,
        }
    }

    pub fn as_context<'a>(
        &'a self,
        input: &'a SettlementPlanningInput<'a>,
    ) -> WorkstationPlanningContext<'a> {
        WorkstationPlanningContext {
            construction_catalog: input.construction_catalog,
            settlement: input.settlement,
            unlock_state: input.unlock_state,
            summary: input.summary,
            resource_targets: input.resource_targets,
            target_deficits: self.context.target_deficits.clone(),
            food_demand: input.food_demand,
            seed_demand: input.seed_demand,
            portable_routing: self.context.portable_routing.clone(),
            labor_priority: input
                .labor_priorities
                .get(self.context.work_category)
                .unwrap_or(1),
            has_public_storage: input.has_public_storage,
            living_workers: input.living_workers,
            portable_recipe_workers: self.context.portable_recipe_workers,
        }
    }
}
