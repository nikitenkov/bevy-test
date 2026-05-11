use bevy::ecs::system::{SystemParam, SystemState};
use serde::{Deserialize, Serialize};

use strum::{Display, EnumIter, EnumMessage, EnumString, IntoEnumIterator};

use super::macros::{impl_entity_collection, impl_enum_map_get_set_iter};
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
#[cfg(test)]
use crate::gameplay::construction::components::{ActiveBuilderLimit, ActiveBuilders};
use crate::gameplay::construction::components::{
    ActiveWorkstationWorkers, AllowedWorkstationRoutes, PublicStorageCapacity,
    WorkstationStationStockPolicy,
};
use crate::gameplay::construction::events::{BuildingPromoted, ConstructionSitePlaced};
#[cfg(test)]
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationBufferOwner, WorkstationOutputBuffer,
    WorkstationStationStock,
};
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, WorkstationWorkbench, WorkstationWorkbenchAssignment,
    WorkstationWorkbenchEntities, WorkstationWorkbenchLifecycle, WorkstationWorkbenchOwner,
    WorkstationWorkbenchSnapshot,
};
use crate::gameplay::crafting::{
    FoodChainOutputKind, FoodRecipeChainBlockerKind, FoodRecipeChainPlan, FoodRecipeChainPlanner,
    RecipeCatalog, RecipeExecutionContext, RecipeId, is_food_processing_input,
    workstation_supports_recipe,
};
use crate::gameplay::economy::catalog::FoodPreferenceTier;
use crate::gameplay::economy::{ResourceCatalog, ResourceId};
use crate::gameplay::farming::{
    CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector,
};
use crate::gameplay::world::WORLD_CALENDAR;
use crate::prelude::*;

const JOBS_PLANNING_DIRTYING_GROUP: &str = "JobsPlanningDirtying";
const DEFAULT_FOOD_MEAL_VALUE: u32 =
    crate::gameplay::economy::catalog::identity::ResourceConsumptionProfile::DEFAULT_MEAL_VALUE
        as u32;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(
    SettlementMembers,
    SettlementStorageMembers,
    SettlementReservationMembers,
    SettlementStorageSummary,
    SettlementResourceTargets,
    SettlementSpoilageLossTracker,
    SettlementLaborPriorities,
    SettlementUnlockState,
    SettlementBuildQueue,
    super::PopulationGrowthStatus
)]
pub struct Settlement;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct PlayerControlledSettlement;

#[derive(SystemParam)]
pub struct PlayerControlledSettlementQuery<'w, 's> {
    settlements: Query<'w, 's, Entity, With<PlayerControlledSettlement>>,
}

impl PlayerControlledSettlementQuery<'_, '_> {
    pub fn first(&self) -> Option<Entity> {
        self.settlements.iter().next()
    }
}

pub fn player_controlled_settlement_in_world(world: &mut World) -> Option<Entity> {
    let mut state = SystemState::<PlayerControlledSettlementQuery>::new(world);
    let queries = state.get(world);
    queries.first()
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AiControlledSettlement;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SettlementId(u64);

impl SettlementId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[relationship(relationship_target = SettlementMembers)]
pub struct BelongsToSettlement(pub Entity);

impl BelongsToSettlement {
    pub const fn settlement(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = BelongsToSettlement)]
pub struct SettlementMembers(Vec<Entity>);

impl_entity_collection!(SettlementMembers, 0);

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct SettlementResourceTargets {
    reserve_days: u32,
    birth_reserve_days: u32,
    targets: BTreeMap<ResourceId, u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodReservePlan {
    pub reserve_days: u32,
    pub fresh_buffer_days_target: u32,
    pub preserved_reserve_days_target: u32,
    pub fresh_edible_target: u32,
    pub preserved_edible_target: u32,
    pub total_edible_target: u32,
    pub fresh_meal_value_target: u32,
    pub preserved_meal_value_target: u32,
    pub total_meal_value_target: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodPreferenceBucket {
    Fresh,
    Preserved,
    Emergency,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FoodPreferenceInventory {
    pub fresh_owned: u32,
    pub preserved_owned: u32,
    pub emergency_owned: u32,
    pub fresh_meal_value_owned: u32,
    pub preserved_meal_value_owned: u32,
    pub emergency_meal_value_owned: u32,
}

impl FoodPreferenceInventory {
    pub const fn non_emergency_owned(self) -> u32 {
        self.fresh_owned.saturating_add(self.preserved_owned)
    }

    pub const fn survival_owned(self) -> u32 {
        self.non_emergency_owned()
            .saturating_add(self.emergency_owned)
    }

    pub const fn non_emergency_meal_value_owned(self) -> u32 {
        self.fresh_meal_value_owned
            .saturating_add(self.preserved_meal_value_owned)
    }

    pub const fn survival_meal_value_owned(self) -> u32 {
        self.non_emergency_meal_value_owned()
            .saturating_add(self.emergency_meal_value_owned)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FoodSecurityProjectionContext<'a> {
    pub living_population: u32,
    pub recipe_catalog: Option<&'a RecipeCatalog>,
    pub economy_policy: Option<&'a EconomyPolicy>,
    pub protected_dual_use_amounts: Option<&'a BTreeMap<ResourceId, u32>>,
    pub unlock_state: Option<&'a SettlementUnlockState>,
    pub construction_catalog: Option<&'a ConstructionCatalog>,
    pub built_workstations: Option<&'a [BuildingContentId]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodSecurityBlocker {
    MissingRecipeChain,
    MissingRecipeUnlock,
    MissingWorkstation,
    ProtectedDualUseStock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodSecurityConvertiblePotential {
    pub source_resource: ResourceId,
    pub target_resource: ResourceId,
    pub expected_meal_value: u32,
    pub source_units_used: u32,
    pub next_recipe: RecipeId,
    pub practical: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodSecurityConvertibleBlocker {
    pub source_resource: ResourceId,
    pub next_recipe: Option<RecipeId>,
    pub blocker: FoodSecurityConvertibleBlockerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodSecurityConvertibleBlockerKind {
    LockedRecipe,
    MissingWorkstation,
    InactiveWorkstation,
    ProtectedDualUseStock,
    NoMealValueOutput,
    MissingInput,
    MissingRecipeChain,
    AmbiguousChain,
    CyclicChain,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoodSecuritySnapshot {
    pub living_population: u32,
    pub direct_edible_owned: u32,
    pub direct_edible_meal_value: u32,
    pub stable_ready_owned: u32,
    pub stable_ready_meal_value: u32,
    pub stable_convertible_owned: u32,
    pub stable_convertible_meal_value: u32,
    pub practical_stable_convertible_owned: u32,
    pub practical_stable_convertible_meal_value: u32,
    pub emergency_owned: u32,
    pub emergency_meal_value: u32,
    pub protected_dual_use_amount: u32,
    pub convertible_potential: Vec<FoodSecurityConvertiblePotential>,
    pub convertible_blockers: Vec<FoodSecurityConvertibleBlocker>,
    pub blockers: Vec<FoodSecurityBlocker>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoodAvailabilityProjection {
    pub fetchable_ready_owned: u32,
    pub fetchable_ready_meal_value: u32,
    pub stranded_output_ready_owned: u32,
    pub stranded_output_ready_meal_value: u32,
    pub pending_ready_to_unload_owned: u32,
    pub pending_ready_to_unload_meal_value: u32,
    pub total_owned_ready_owned: u32,
    pub total_owned_ready_meal_value: u32,
    pub fetchable_stable_ready_owned: u32,
    pub fetchable_stable_ready_meal_value: u32,
    pub stranded_stable_ready_owned: u32,
    pub stranded_stable_ready_meal_value: u32,
    pub practical_stable_convertible_owned: u32,
    pub practical_stable_convertible_meal_value: u32,
    pub emergency_owned: u32,
    pub emergency_meal_value: u32,
    pub protected_dual_use_amount: u32,
    pub convertible_potential: Vec<FoodSecurityConvertiblePotential>,
    pub convertible_blockers: Vec<FoodSecurityConvertibleBlocker>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FoodAvailabilityWorkstationSnapshot {
    pub buffers: WorkstationBuffers,
    pub reserved_output: BTreeMap<ResourceId, u32>,
    pub workbenches: Vec<WorkstationWorkbenchSnapshot>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FoodAvailabilityProjectionContext<'a> {
    pub food_security: FoodSecurityProjectionContext<'a>,
    pub workstations: &'a [FoodAvailabilityWorkstationSnapshot],
}

impl FoodSecuritySnapshot {
    pub const fn ready_meal_value_owned(&self) -> u32 {
        self.direct_edible_meal_value
    }

    pub const fn survival_meal_value_owned(&self) -> u32 {
        self.ready_meal_value_owned()
            .saturating_add(self.emergency_meal_value)
    }

    pub const fn ready_coverage_days_tenths(&self) -> u32 {
        if self.living_population == 0 {
            self.ready_meal_value_owned()
        } else {
            self.ready_meal_value_owned() / self.living_population
        }
    }

    pub const fn survival_coverage_days_tenths(&self) -> u32 {
        if self.living_population == 0 {
            self.survival_meal_value_owned()
        } else {
            self.survival_meal_value_owned() / self.living_population
        }
    }
}

fn add_food_projection_amount(
    owned: &mut u32,
    meal_value: &mut u32,
    resource_catalog: &ResourceCatalog,
    resource: ResourceId,
    amount: u32,
) {
    *owned = owned.saturating_add(amount);
    *meal_value = meal_value.saturating_add(
        resource_catalog
            .food_meal_value_for_amount(resource, amount)
            .unwrap_or_default(),
    );
}

pub fn food_availability_projection(
    storage: &SettlementStorageSummary,
    resource_catalog: &ResourceCatalog,
    context: FoodAvailabilityProjectionContext<'_>,
) -> FoodAvailabilityProjection {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    let owned = owned_food_security_snapshot(storage, resource_catalog, context.food_security);
    let mut projection = FoodAvailabilityProjection {
        total_owned_ready_owned: owned.direct_edible_owned,
        total_owned_ready_meal_value: owned.direct_edible_meal_value,
        practical_stable_convertible_owned: owned.practical_stable_convertible_owned,
        practical_stable_convertible_meal_value: owned.practical_stable_convertible_meal_value,
        emergency_owned: owned.emergency_owned,
        emergency_meal_value: owned.emergency_meal_value,
        protected_dual_use_amount: owned.protected_dual_use_amount,
        convertible_potential: owned.convertible_potential,
        convertible_blockers: owned.convertible_blockers,
        ..Default::default()
    };

    for (resource, summary) in storage.iter() {
        if taxonomy_queries.is_immediate_edible_food(resource_catalog, resource) {
            add_food_projection_amount(
                &mut projection.fetchable_ready_owned,
                &mut projection.fetchable_ready_meal_value,
                resource_catalog,
                resource,
                summary.fetchable_public,
            );
        }
        if taxonomy_queries.is_stable_food(resource_catalog, resource) {
            add_food_projection_amount(
                &mut projection.fetchable_stable_ready_owned,
                &mut projection.fetchable_stable_ready_meal_value,
                resource_catalog,
                resource,
                summary.fetchable_public,
            );
        }
    }

    for workstation in context.workstations {
        for (resource, amount) in workstation.buffers.output().iter() {
            let available = amount.saturating_sub(
                workstation
                    .reserved_output
                    .get(&resource)
                    .copied()
                    .unwrap_or_default()
                    .min(amount),
            );
            if taxonomy_queries.is_immediate_edible_food(resource_catalog, resource) {
                add_food_projection_amount(
                    &mut projection.stranded_output_ready_owned,
                    &mut projection.stranded_output_ready_meal_value,
                    resource_catalog,
                    resource,
                    available,
                );
            }
            if taxonomy_queries.is_stable_food(resource_catalog, resource) {
                add_food_projection_amount(
                    &mut projection.stranded_stable_ready_owned,
                    &mut projection.stranded_stable_ready_meal_value,
                    resource_catalog,
                    resource,
                    available,
                );
            }
        }

        for workbench in workstation
            .workbenches
            .iter()
            .filter(|workbench| workbench.lifecycle.is_ready_to_unload())
        {
            for (resource, amount) in workbench.inventory.iter() {
                if taxonomy_queries.is_immediate_edible_food(resource_catalog, resource) {
                    add_food_projection_amount(
                        &mut projection.pending_ready_to_unload_owned,
                        &mut projection.pending_ready_to_unload_meal_value,
                        resource_catalog,
                        resource,
                        amount,
                    );
                }
            }
        }
    }

    projection
}

fn has_season_scale_shelf_life(resource_catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    resource_catalog
        .initial_spoilage_duration(resource)
        .is_some_and(|duration| duration.as_hours() > WORLD_CALENDAR.hours_per_season())
}

fn food_security_plan_priority(plan: FoodRecipeChainPlan) -> (u8, usize, usize, ResourceId) {
    let output_priority = match plan.output_kind {
        FoodChainOutputKind::Preserved => 0,
        FoodChainOutputKind::Fresh => 1,
    };

    (
        output_priority,
        plan.hops,
        plan.next_recipe.raw(),
        plan.target_resource,
    )
}

fn better_food_security_plan(left: FoodRecipeChainPlan, right: FoodRecipeChainPlan) -> bool {
    let left_efficiency =
        u64::from(left.meal_value_per_run) * u64::from(right.source_units_per_run);
    let right_efficiency =
        u64::from(right.meal_value_per_run) * u64::from(left.source_units_per_run);

    if left_efficiency != right_efficiency {
        return left_efficiency > right_efficiency;
    }

    food_security_plan_priority(left) < food_security_plan_priority(right)
}

fn recipe_chain_blocker_priority(blocker: FoodRecipeChainBlockerKind) -> u8 {
    match blocker {
        FoodRecipeChainBlockerKind::AmbiguousChain => 0,
        FoodRecipeChainBlockerKind::CyclicChain => 1,
        FoodRecipeChainBlockerKind::ZeroMealValueOutput => 2,
        FoodRecipeChainBlockerKind::NoViableChain => 3,
        FoodRecipeChainBlockerKind::MissingInputs => 4,
    }
}

const fn convertible_blocker_priority(blocker: FoodSecurityConvertibleBlockerKind) -> u8 {
    match blocker {
        FoodSecurityConvertibleBlockerKind::LockedRecipe => 0,
        FoodSecurityConvertibleBlockerKind::MissingWorkstation => 1,
        FoodSecurityConvertibleBlockerKind::InactiveWorkstation => 2,
        FoodSecurityConvertibleBlockerKind::ProtectedDualUseStock => 3,
        FoodSecurityConvertibleBlockerKind::AmbiguousChain => 4,
        FoodSecurityConvertibleBlockerKind::CyclicChain => 5,
        FoodSecurityConvertibleBlockerKind::NoMealValueOutput => 6,
        FoodSecurityConvertibleBlockerKind::MissingRecipeChain => 7,
        FoodSecurityConvertibleBlockerKind::MissingInput => 8,
    }
}

const fn map_chain_blocker(
    blocker: FoodRecipeChainBlockerKind,
) -> FoodSecurityConvertibleBlockerKind {
    match blocker {
        FoodRecipeChainBlockerKind::MissingInputs => {
            FoodSecurityConvertibleBlockerKind::MissingInput
        }
        FoodRecipeChainBlockerKind::NoViableChain => {
            FoodSecurityConvertibleBlockerKind::MissingRecipeChain
        }
        FoodRecipeChainBlockerKind::AmbiguousChain => {
            FoodSecurityConvertibleBlockerKind::AmbiguousChain
        }
        FoodRecipeChainBlockerKind::CyclicChain => FoodSecurityConvertibleBlockerKind::CyclicChain,
        FoodRecipeChainBlockerKind::ZeroMealValueOutput => {
            FoodSecurityConvertibleBlockerKind::NoMealValueOutput
        }
    }
}

fn best_food_security_plan(
    planner: &FoodRecipeChainPlanner,
    resource: ResourceId,
) -> Result<FoodRecipeChainPlan, FoodRecipeChainBlockerKind> {
    let mut best_plan = None;
    let mut best_blocker = None;

    for output_kind in [FoodChainOutputKind::Fresh, FoodChainOutputKind::Preserved] {
        match planner.choose_plan(resource, output_kind) {
            Ok(plan) => {
                if best_plan.is_none_or(|current| better_food_security_plan(plan, current)) {
                    best_plan = Some(plan);
                }
            }
            Err(blocker) => {
                if best_blocker.is_none_or(|current| {
                    recipe_chain_blocker_priority(blocker) < recipe_chain_blocker_priority(current)
                }) {
                    best_blocker = Some(blocker);
                }
            }
        }
    }

    best_plan.ok_or_else(|| best_blocker.unwrap_or(FoodRecipeChainBlockerKind::NoViableChain))
}

fn immediate_chain_output_resource(
    recipe_catalog: &RecipeCatalog,
    recipe: RecipeId,
    target_resource: ResourceId,
) -> Option<ResourceId> {
    let definition = recipe_catalog.definition(recipe);
    if definition
        .outputs
        .iter()
        .any(|output| output.resource == target_resource)
    {
        None
    } else if definition.outputs.len() == 1 {
        Some(definition.outputs[0].resource)
    } else {
        None
    }
}

pub fn practical_food_security_blocker(
    planner: &FoodRecipeChainPlanner,
    recipe_catalog: &RecipeCatalog,
    context: FoodSecurityProjectionContext<'_>,
    source_resource: ResourceId,
    output_kind: FoodChainOutputKind,
) -> Option<FoodSecurityConvertibleBlocker> {
    let (unlock_state, construction_catalog, built_workstations) = match (
        context.unlock_state,
        context.construction_catalog,
        context.built_workstations,
    ) {
        (Some(unlock_state), Some(construction_catalog), Some(built_workstations)) => {
            (unlock_state, construction_catalog, built_workstations)
        }
        _ => return None,
    };
    let plan = planner.choose_plan(source_resource, output_kind).ok()?;

    if !is_recipe_unlocked(recipe_catalog, unlock_state, plan.next_recipe) {
        return Some(FoodSecurityConvertibleBlocker {
            source_resource,
            next_recipe: Some(plan.next_recipe),
            blocker: FoodSecurityConvertibleBlockerKind::LockedRecipe,
        });
    }

    let definition = recipe_catalog.definition(plan.next_recipe);
    let supports_portable = definition.supports_execution_context(RecipeExecutionContext::Portable);
    let has_workstation = built_workstations.iter().any(|building_kind| {
        workstation_supports_recipe(
            recipe_catalog,
            construction_catalog,
            building_kind,
            plan.next_recipe,
        )
    });
    if !supports_portable && !has_workstation {
        return Some(FoodSecurityConvertibleBlocker {
            source_resource,
            next_recipe: Some(plan.next_recipe),
            blocker: FoodSecurityConvertibleBlockerKind::MissingWorkstation,
        });
    }

    immediate_chain_output_resource(recipe_catalog, plan.next_recipe, plan.target_resource)
        .and_then(|next_resource| {
            practical_food_security_blocker(
                planner,
                recipe_catalog,
                context,
                next_resource,
                output_kind,
            )
            .map(|blocker| FoodSecurityConvertibleBlocker {
                source_resource,
                ..blocker
            })
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementResourceShortage {
    pub resource: ResourceId,
    pub owned: u32,
    pub target: u32,
    pub deficit: u32,
}

pub const DEFAULT_SETTLEMENT_RESERVE_DAYS: u32 = 5;

pub fn food_preference_bucket(
    resource_catalog: &ResourceCatalog,
    resource: ResourceId,
) -> Option<FoodPreferenceBucket> {
    food_preference_tier(resource_catalog, resource).map(|tier| match tier {
        FoodPreferenceTier::Fresh => FoodPreferenceBucket::Fresh,
        FoodPreferenceTier::Preserved => FoodPreferenceBucket::Preserved,
        FoodPreferenceTier::LastResort => FoodPreferenceBucket::Emergency,
    })
}

fn food_preference_tier(
    resource_catalog: &ResourceCatalog,
    resource: ResourceId,
) -> Option<FoodPreferenceTier> {
    resource_catalog
        .consumption_profile(resource)
        .map(|profile| profile.preference_tier)
        .or_else(|| {
            if resource_catalog.has_semantic(resource, resource_semantics::FRESH_EDIBLE) {
                Some(FoodPreferenceTier::Fresh)
            } else if resource_catalog.has_semantic(resource, resource_semantics::PRESERVED_EDIBLE)
            {
                Some(FoodPreferenceTier::Preserved)
            } else if resource_catalog
                .has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE)
            {
                Some(FoodPreferenceTier::LastResort)
            } else {
                None
            }
        })
}

pub fn owned_food_preference_inventory(
    storage: &SettlementStorageSummary,
    resource_catalog: &ResourceCatalog,
) -> FoodPreferenceInventory {
    let mut inventory = FoodPreferenceInventory::default();

    for (resource, summary) in storage.iter() {
        let meal_value = resource_catalog
            .food_meal_value_for_amount(resource, summary.total_owned)
            .unwrap_or_default();
        match food_preference_bucket(resource_catalog, resource) {
            Some(FoodPreferenceBucket::Fresh) => {
                inventory.fresh_owned = inventory.fresh_owned.saturating_add(summary.total_owned);
                inventory.fresh_meal_value_owned =
                    inventory.fresh_meal_value_owned.saturating_add(meal_value);
            }
            Some(FoodPreferenceBucket::Preserved) => {
                inventory.preserved_owned = inventory
                    .preserved_owned
                    .saturating_add(summary.total_owned);
                inventory.preserved_meal_value_owned = inventory
                    .preserved_meal_value_owned
                    .saturating_add(meal_value);
            }
            Some(FoodPreferenceBucket::Emergency) => {
                inventory.emergency_owned = inventory
                    .emergency_owned
                    .saturating_add(summary.total_owned);
                inventory.emergency_meal_value_owned = inventory
                    .emergency_meal_value_owned
                    .saturating_add(meal_value);
            }
            None => {}
        }
    }

    inventory
}

pub fn owned_food_security_snapshot(
    storage: &SettlementStorageSummary,
    resource_catalog: &ResourceCatalog,
    context: FoodSecurityProjectionContext<'_>,
) -> FoodSecuritySnapshot {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    let recipe_chain_planner = context
        .recipe_catalog
        .map(|recipe_catalog| FoodRecipeChainPlanner::new(resource_catalog, recipe_catalog));
    let mut snapshot = FoodSecuritySnapshot {
        living_population: context.living_population,
        ..Default::default()
    };

    let _ = context.economy_policy;

    for (resource, summary) in storage.iter() {
        let meal_value = resource_catalog
            .food_meal_value_for_amount(resource, summary.total_owned)
            .unwrap_or_default();
        let protected_dual_use_amount = context
            .protected_dual_use_amounts
            .and_then(|amounts| amounts.get(&resource).copied())
            .unwrap_or_default()
            .min(summary.total_owned);
        if taxonomy_queries.is_immediate_edible_food(resource_catalog, resource) {
            snapshot.direct_edible_owned = snapshot
                .direct_edible_owned
                .saturating_add(summary.total_owned);
            snapshot.direct_edible_meal_value =
                snapshot.direct_edible_meal_value.saturating_add(meal_value);
        }
        if taxonomy_queries.is_stable_food(resource_catalog, resource) {
            snapshot.stable_ready_owned = snapshot
                .stable_ready_owned
                .saturating_add(summary.total_owned);
            snapshot.stable_ready_meal_value =
                snapshot.stable_ready_meal_value.saturating_add(meal_value);
        }
        snapshot.protected_dual_use_amount = snapshot
            .protected_dual_use_amount
            .saturating_add(protected_dual_use_amount);
        if protected_dual_use_amount > 0
            && protected_dual_use_amount == summary.total_owned
            && is_food_processing_input(resource, resource_catalog)
        {
            snapshot
                .convertible_blockers
                .push(FoodSecurityConvertibleBlocker {
                    source_resource: resource,
                    next_recipe: None,
                    blocker: FoodSecurityConvertibleBlockerKind::ProtectedDualUseStock,
                });
            if !snapshot
                .blockers
                .contains(&FoodSecurityBlocker::ProtectedDualUseStock)
            {
                snapshot
                    .blockers
                    .push(FoodSecurityBlocker::ProtectedDualUseStock);
            }
        }
        let convertible_owned = summary
            .total_owned
            .saturating_sub(protected_dual_use_amount);
        if convertible_owned > 0
            && !taxonomy_queries.is_immediate_edible_food(resource_catalog, resource)
            && is_food_processing_input(resource, resource_catalog)
            && let Some(planner) = recipe_chain_planner.as_ref()
        {
            match best_food_security_plan(planner, resource) {
                Ok(plan) => {
                    let source_units_used = (convertible_owned / plan.source_units_per_run)
                        .saturating_mul(plan.source_units_per_run);
                    if source_units_used > 0 {
                        let practical_blocker = context.recipe_catalog.and_then(|recipe_catalog| {
                            practical_food_security_blocker(
                                planner,
                                recipe_catalog,
                                context,
                                resource,
                                plan.output_kind,
                            )
                        });
                        let expected_meal_value = (source_units_used / plan.source_units_per_run)
                            .saturating_mul(plan.meal_value_per_run);
                        snapshot
                            .convertible_potential
                            .push(FoodSecurityConvertiblePotential {
                                source_resource: resource,
                                target_resource: plan.target_resource,
                                expected_meal_value,
                                source_units_used,
                                next_recipe: plan.next_recipe,
                                practical: practical_blocker.is_none(),
                            });
                        if has_season_scale_shelf_life(resource_catalog, resource) {
                            snapshot.stable_convertible_owned = snapshot
                                .stable_convertible_owned
                                .saturating_add(source_units_used);
                            snapshot.stable_convertible_meal_value = snapshot
                                .stable_convertible_meal_value
                                .saturating_add(expected_meal_value);
                            if practical_blocker.is_none() {
                                snapshot.practical_stable_convertible_owned = snapshot
                                    .practical_stable_convertible_owned
                                    .saturating_add(source_units_used);
                                snapshot.practical_stable_convertible_meal_value = snapshot
                                    .practical_stable_convertible_meal_value
                                    .saturating_add(expected_meal_value);
                            }
                        }
                        if let Some(blocker) = practical_blocker {
                            snapshot.convertible_blockers.push(blocker);
                            match blocker.blocker {
                                FoodSecurityConvertibleBlockerKind::LockedRecipe => {
                                    if !snapshot
                                        .blockers
                                        .contains(&FoodSecurityBlocker::MissingRecipeUnlock)
                                    {
                                        snapshot
                                            .blockers
                                            .push(FoodSecurityBlocker::MissingRecipeUnlock);
                                    }
                                }
                                FoodSecurityConvertibleBlockerKind::MissingWorkstation
                                | FoodSecurityConvertibleBlockerKind::InactiveWorkstation => {
                                    if !snapshot
                                        .blockers
                                        .contains(&FoodSecurityBlocker::MissingWorkstation)
                                    {
                                        snapshot
                                            .blockers
                                            .push(FoodSecurityBlocker::MissingWorkstation);
                                    }
                                }
                                FoodSecurityConvertibleBlockerKind::ProtectedDualUseStock => {
                                    if !snapshot
                                        .blockers
                                        .contains(&FoodSecurityBlocker::ProtectedDualUseStock)
                                    {
                                        snapshot
                                            .blockers
                                            .push(FoodSecurityBlocker::ProtectedDualUseStock);
                                    }
                                }
                                FoodSecurityConvertibleBlockerKind::NoMealValueOutput
                                | FoodSecurityConvertibleBlockerKind::MissingInput
                                | FoodSecurityConvertibleBlockerKind::MissingRecipeChain
                                | FoodSecurityConvertibleBlockerKind::AmbiguousChain
                                | FoodSecurityConvertibleBlockerKind::CyclicChain => {
                                    if !snapshot
                                        .blockers
                                        .contains(&FoodSecurityBlocker::MissingRecipeChain)
                                    {
                                        snapshot
                                            .blockers
                                            .push(FoodSecurityBlocker::MissingRecipeChain);
                                    }
                                }
                            }
                        }
                    }
                }
                Err(blocker) => {
                    snapshot
                        .convertible_blockers
                        .push(FoodSecurityConvertibleBlocker {
                            source_resource: resource,
                            next_recipe: None,
                            blocker: map_chain_blocker(blocker),
                        });
                    if !snapshot
                        .blockers
                        .contains(&FoodSecurityBlocker::MissingRecipeChain)
                    {
                        snapshot
                            .blockers
                            .push(FoodSecurityBlocker::MissingRecipeChain);
                    }
                }
            }
        }
        if matches!(
            food_preference_bucket(resource_catalog, resource),
            Some(FoodPreferenceBucket::Emergency)
        ) {
            snapshot.emergency_owned = snapshot.emergency_owned.saturating_add(summary.total_owned);
            snapshot.emergency_meal_value =
                snapshot.emergency_meal_value.saturating_add(meal_value);
        }
    }

    snapshot.convertible_potential.sort_by(|left, right| {
        (
            resource_catalog.key(left.source_resource),
            resource_catalog.key(left.target_resource),
            left.next_recipe.raw(),
        )
            .cmp(&(
                resource_catalog.key(right.source_resource),
                resource_catalog.key(right.target_resource),
                right.next_recipe.raw(),
            ))
    });
    snapshot.convertible_blockers.sort_by(|left, right| {
        (
            resource_catalog.key(left.source_resource),
            convertible_blocker_priority(left.blocker),
            left.next_recipe.map(RecipeId::raw).unwrap_or(usize::MAX),
        )
            .cmp(&(
                resource_catalog.key(right.source_resource),
                convertible_blocker_priority(right.blocker),
                right.next_recipe.map(RecipeId::raw).unwrap_or(usize::MAX),
            ))
    });

    snapshot
}

impl Default for SettlementResourceTargets {
    fn default() -> Self {
        Self {
            reserve_days: DEFAULT_SETTLEMENT_RESERVE_DAYS,
            birth_reserve_days: DEFAULT_SETTLEMENT_RESERVE_DAYS,
            targets: BTreeMap::new(),
        }
    }
}

impl SettlementResourceTargets {
    pub fn from_catalog(catalog: &ResourceCatalog) -> Self {
        Self {
            reserve_days: DEFAULT_SETTLEMENT_RESERVE_DAYS,
            birth_reserve_days: DEFAULT_SETTLEMENT_RESERVE_DAYS,
            targets: catalog.tracked_target_roster().collect(),
        }
    }

    pub fn dormant_outpost(catalog: &ResourceCatalog) -> Self {
        Self {
            reserve_days: 0,
            birth_reserve_days: 0,
            targets: catalog
                .tracked_target_roster()
                .map(|(resource, _default_amount)| (resource, 0))
                .collect(),
        }
    }

    pub const fn reserve_days(&self) -> u32 {
        self.reserve_days
    }

    pub const fn set_reserve_days(&mut self, reserve_days: u32) {
        self.reserve_days = reserve_days;
    }

    pub const fn birth_reserve_days(&self) -> u32 {
        self.birth_reserve_days
    }

    pub fn set_birth_reserve_days(&mut self, birth_reserve_days: u32) {
        self.birth_reserve_days = birth_reserve_days;
    }

    pub fn get(&self, resource: ResourceId) -> Option<u32> {
        self.targets.get(&resource).copied()
    }

    pub fn set(&mut self, resource: ResourceId, target: u32) {
        self.targets.insert(resource, target);
    }

    pub fn iter(&self) -> impl Iterator<Item = (ResourceId, u32)> + '_ {
        self.targets
            .iter()
            .map(|(resource, amount)| (*resource, *amount))
    }
}

pub fn derive_food_reserve_plan(
    targets: &SettlementResourceTargets,
    living_population: u32,
) -> FoodReservePlan {
    let reserve_days = targets.reserve_days();
    let fresh_buffer_days_target = reserve_days.min(2);
    let preserved_reserve_days_target = reserve_days.saturating_sub(fresh_buffer_days_target);
    let fresh_edible_target = fresh_buffer_days_target.saturating_mul(living_population);
    let preserved_edible_target = preserved_reserve_days_target.saturating_mul(living_population);
    let fresh_meal_value_target = fresh_edible_target.saturating_mul(DEFAULT_FOOD_MEAL_VALUE);
    let preserved_meal_value_target =
        preserved_edible_target.saturating_mul(DEFAULT_FOOD_MEAL_VALUE);

    FoodReservePlan {
        reserve_days,
        fresh_buffer_days_target,
        preserved_reserve_days_target,
        fresh_edible_target,
        preserved_edible_target,
        total_edible_target: fresh_edible_target.saturating_add(preserved_edible_target),
        fresh_meal_value_target,
        preserved_meal_value_target,
        total_meal_value_target: fresh_meal_value_target
            .saturating_add(preserved_meal_value_target),
    }
}

pub fn settlement_resource_shortages(
    targets: &SettlementResourceTargets,
    storage: &SettlementStorageSummary,
) -> Vec<SettlementResourceShortage> {
    let mut shortages = targets
        .iter()
        .filter_map(|(resource, target)| {
            let owned = storage
                .get(resource)
                .map_or(0, |summary| summary.total_owned);
            let deficit = target.saturating_sub(owned);

            (deficit > 0).then_some(SettlementResourceShortage {
                resource,
                owned,
                target,
                deficit,
            })
        })
        .collect::<Vec<_>>();

    shortages.sort_by_key(|shortage| {
        (
            std::cmp::Reverse(shortage.deficit),
            std::cmp::Reverse(shortage.target),
            shortage.resource,
        )
    });
    shortages
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    EnumIter,
    EnumMessage,
    EnumString,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Serialize, Deserialize)]
#[strum(serialize_all = "snake_case")]
pub enum WorkCategory {
    #[strum(message = "Gathering")]
    Gathering,
    #[strum(message = "Hauling")]
    Hauling,
    #[strum(message = "Construction")]
    Construction,
    #[strum(message = "Farming")]
    Farming,
    #[strum(message = "Processing")]
    Processing,
    #[strum(message = "Forestry")]
    Forestry,
}

impl WorkCategory {
    pub fn label(self) -> &'static str {
        self.get_message()
            .expect("work categories should declare labels")
    }
}

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct SettlementLaborPriorities {
    priorities: BTreeMap<WorkCategory, i32>,
}

impl Default for SettlementLaborPriorities {
    fn default() -> Self {
        Self {
            priorities: WorkCategory::iter().map(|category| (category, 1)).collect(),
        }
    }
}

impl_enum_map_get_set_iter!(SettlementLaborPriorities, priorities, WorkCategory, i32);

#[derive(Component, Debug, Clone, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct SettlementUnlockState {
    unlocked: BTreeSet<Unlock>,
}

impl SettlementUnlockState {
    pub fn is_unlocked(&self, unlock: impl Into<Unlock>) -> bool {
        let unlock = unlock.into();
        self.unlocked.contains(&unlock)
    }

    pub fn unlock(&mut self, unlock: impl Into<Unlock>) {
        self.unlocked.insert(unlock.into());
    }

    pub fn iter(&self) -> impl Iterator<Item = Unlock> + '_ {
        self.unlocked.iter().cloned()
    }

    pub fn set_unlocked(&mut self, unlock: impl Into<Unlock>, unlocked: bool) -> bool {
        let unlock = unlock.into();
        if unlocked {
            self.unlocked.insert(unlock)
        } else {
            self.unlocked.remove(&unlock)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub struct QueuedBuildOrder {
    pub building: BuildingContentId,
    pub site: Entity,
}

#[derive(Component, Debug, Clone, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct SettlementBuildQueue {
    entries: Vec<QueuedBuildOrder>,
}

impl SettlementBuildQueue {
    pub fn push(&mut self, entry: QueuedBuildOrder) {
        self.entries.push(entry);
    }

    pub fn remove_site(&mut self, site: Entity) -> bool {
        let len_before = self.entries.len();
        self.entries.retain(|entry| entry.site != site);
        self.entries.len() != len_before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = QueuedBuildOrder> + '_ {
        self.entries.iter().cloned()
    }
}

pub fn queue_placed_construction_sites(
    mut placed_sites: ResMut<Messages<ConstructionSitePlaced>>,
    mut build_queues: Query<&mut SettlementBuildQueue>,
) {
    for message in placed_sites.drain() {
        let Ok(mut build_queue) = build_queues.get_mut(message.settlement) else {
            continue;
        };
        build_queue.push(QueuedBuildOrder {
            building: message.building,
            site: message.entity,
        });
    }
}

pub fn remove_promoted_sites_from_build_queues(
    mut promoted: MessageReader<BuildingPromoted>,
    belongs_to_settlement: Query<&BelongsToSettlement>,
    mut build_queues: Query<&mut SettlementBuildQueue>,
) {
    for message in promoted.read() {
        let Ok(belongs_to) = belongs_to_settlement.get(message.entity) else {
            continue;
        };
        let Ok(mut build_queue) = build_queues.get_mut(belongs_to.settlement()) else {
            continue;
        };
        build_queue.remove_site(message.entity);
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, EnumIter, Display, EnumMessage,
)]
pub enum SettlementSimulationDirtyReason {
    #[strum(serialize = "storage_summary", message = "storage summary")]
    StorageSummary,
    #[strum(serialize = "jobs_planning_inputs", message = "jobs planning inputs")]
    JobsPlanningInputs,
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SettlementSimulationDirtyFlags {
    dirty_by_settlement: BTreeMap<Entity, BTreeSet<SettlementSimulationDirtyReason>>,
    dirty_by_reason: BTreeMap<SettlementSimulationDirtyReason, BTreeSet<Entity>>,
}

impl SettlementSimulationDirtyFlags {
    pub fn mark(&mut self, settlement: Entity, reason: SettlementSimulationDirtyReason) -> bool {
        let is_new_mark = self
            .dirty_by_settlement
            .entry(settlement)
            .or_default()
            .insert(reason);
        if is_new_mark {
            self.dirty_by_reason
                .entry(reason)
                .or_default()
                .insert(settlement);
        }
        is_new_mark
    }

    pub fn is_dirty(&self, settlement: Entity, reason: SettlementSimulationDirtyReason) -> bool {
        self.dirty_by_settlement
            .get(&settlement)
            .is_some_and(|reasons| reasons.contains(&reason))
    }

    pub fn reasons_for(
        &self,
        settlement: Entity,
    ) -> impl Iterator<Item = SettlementSimulationDirtyReason> + '_ {
        self.dirty_by_settlement
            .get(&settlement)
            .into_iter()
            .flat_map(|reasons| reasons.iter().copied())
    }

    pub fn settlements_for(
        &self,
        reason: SettlementSimulationDirtyReason,
    ) -> impl Iterator<Item = Entity> + '_ {
        self.dirty_by_reason
            .get(&reason)
            .into_iter()
            .flat_map(|settlements| settlements.iter().copied())
    }

    pub fn clear_reason(
        &mut self,
        settlement: Entity,
        reason: SettlementSimulationDirtyReason,
    ) -> bool {
        let Some(remove_settlement_entry) =
            self.dirty_by_settlement
                .get_mut(&settlement)
                .and_then(|reasons| {
                    let removed = reasons.remove(&reason);
                    if !removed {
                        return None;
                    }
                    Some(reasons.is_empty())
                })
        else {
            return false;
        };
        if remove_settlement_entry {
            self.dirty_by_settlement.remove(&settlement);
        }

        let settlements = self
            .dirty_by_reason
            .get_mut(&reason)
            .expect("dirty reason index should exist for tracked reasons");
        assert!(
            settlements.remove(&settlement),
            "dirty reason index should contain cleared settlements",
        );
        if settlements.is_empty() {
            self.dirty_by_reason.remove(&reason);
        }
        true
    }

    pub fn clear_reason_for_settlements(
        &mut self,
        reason: SettlementSimulationDirtyReason,
        settlements: impl IntoIterator<Item = Entity>,
    ) -> u64 {
        let mut cleared = Vec::new();
        let remove_reason_entry = {
            let Some(reason_settlements) = self.dirty_by_reason.get_mut(&reason) else {
                return 0;
            };
            for settlement in settlements {
                if reason_settlements.remove(&settlement) {
                    cleared.push(settlement);
                }
            }
            reason_settlements.is_empty()
        };
        if remove_reason_entry {
            self.dirty_by_reason.remove(&reason);
        }
        for settlement in &cleared {
            let remove_settlement_entry =
                self.dirty_by_settlement
                    .get_mut(settlement)
                    .is_some_and(|reasons| {
                        let removed = reasons.remove(&reason);
                        assert!(
                            removed,
                            "dirty settlement index should contain every cleared reason"
                        );
                        reasons.is_empty()
                    });
            if remove_settlement_entry {
                self.dirty_by_settlement.remove(settlement);
            }
        }
        u64::try_from(cleared.len()).unwrap_or(u64::MAX)
    }
}

#[derive(SystemParam)]
pub struct SettlementSimulationDirtying<'w, 's> {
    dirty: Option<ResMut<'w, SettlementSimulationDirtyFlags>>,
    perf_collector: Option<Res<'w, AppPerformanceCollector>>,
    settlements: Query<'w, 's, (), With<Settlement>>,
    memberships: Query<'w, 's, &'static BelongsToSettlement>,
}

impl SettlementSimulationDirtying<'_, '_> {
    pub fn mark_settlement_dirty(
        &mut self,
        settlement: Entity,
        reason: SettlementSimulationDirtyReason,
    ) {
        let perf_collector = self.perf_collector.as_ref().map(|collector| &collector.0);
        let Some(dirty) = self.dirty.as_deref_mut() else {
            return;
        };
        let is_new_mark = dirty.mark(settlement, reason);
        record_jobs_planning_dirty_mark(perf_collector, reason, is_new_mark);
    }

    pub fn mark_settlements_dirty(
        &mut self,
        settlements: impl IntoIterator<Item = Entity>,
        reason: SettlementSimulationDirtyReason,
    ) {
        let perf_collector = self.perf_collector.as_ref().map(|collector| &collector.0);
        let Some(dirty) = self.dirty.as_deref_mut() else {
            return;
        };
        for settlement in settlements {
            let is_new_mark = dirty.mark(settlement, reason);
            record_jobs_planning_dirty_mark(perf_collector, reason, is_new_mark);
        }
    }

    pub fn mark_entities_dirty(
        &mut self,
        entities: impl IntoIterator<Item = Entity>,
        reason: SettlementSimulationDirtyReason,
    ) {
        let settlements = entities
            .into_iter()
            .filter_map(|entity| self.settlement_for_dirty_entity(entity))
            .collect::<BTreeSet<_>>();
        self.mark_settlements_dirty(settlements, reason);
    }

    fn settlement_for_dirty_entity(&self, entity: Entity) -> Option<Entity> {
        if self.settlements.get(entity).is_ok() {
            Some(entity)
        } else {
            self.memberships
                .get(entity)
                .ok()
                .map(|belongs_to| belongs_to.settlement())
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct JobsPlanningInputDirtySettlementFlags {
    citizen: bool,
    construction_site: bool,
    workstation: bool,
    workstation_buffer: bool,
    field: bool,
    public_storage_capacity: bool,
}

impl JobsPlanningInputDirtySettlementFlags {
    pub const fn citizen_changed() -> Self {
        Self {
            citizen: true,
            construction_site: false,
            workstation: false,
            workstation_buffer: false,
            field: false,
            public_storage_capacity: false,
        }
    }

    pub const fn construction_site_changed() -> Self {
        Self {
            citizen: false,
            construction_site: true,
            workstation: false,
            workstation_buffer: false,
            field: false,
            public_storage_capacity: false,
        }
    }

    pub const fn workstation_changed() -> Self {
        Self {
            citizen: false,
            construction_site: false,
            workstation: true,
            workstation_buffer: false,
            field: false,
            public_storage_capacity: false,
        }
    }

    pub const fn workstation_buffer_changed() -> Self {
        Self {
            citizen: false,
            construction_site: false,
            workstation: false,
            workstation_buffer: true,
            field: false,
            public_storage_capacity: false,
        }
    }

    pub const fn field_changed() -> Self {
        Self {
            citizen: false,
            construction_site: false,
            workstation: false,
            workstation_buffer: false,
            field: true,
            public_storage_capacity: false,
        }
    }

    pub const fn public_storage_capacity_changed() -> Self {
        Self {
            citizen: false,
            construction_site: false,
            workstation: false,
            workstation_buffer: false,
            field: false,
            public_storage_capacity: true,
        }
    }

    pub const fn has_live_row_changes(self) -> bool {
        self.citizen
            || self.construction_site
            || self.workstation
            || self.workstation_buffer
            || self.field
            || self.public_storage_capacity
    }

    pub const fn has_construction_site_changes(self) -> bool {
        self.construction_site
    }

    pub const fn has_workstation_changes(self) -> bool {
        self.workstation || self.workstation_buffer
    }

    fn merge(&mut self, other: Self) {
        self.citizen |= other.citizen;
        self.construction_site |= other.construction_site;
        self.workstation |= other.workstation;
        self.workstation_buffer |= other.workstation_buffer;
        self.field |= other.field;
        self.public_storage_capacity |= other.public_storage_capacity;
    }

    fn is_empty(self) -> bool {
        !self.has_live_row_changes()
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct JobsPlanningInputDirtySettlements(
    BTreeMap<Entity, JobsPlanningInputDirtySettlementFlags>,
);

impl JobsPlanningInputDirtySettlements {
    pub fn settlement_flags(&self, settlement: Entity) -> JobsPlanningInputDirtySettlementFlags {
        self.0.get(&settlement).copied().unwrap_or_default()
    }

    pub fn clear_settlements(&mut self, settlements: impl IntoIterator<Item = Entity>) {
        for settlement in settlements {
            self.0.remove(&settlement);
        }
    }

    fn mark(&mut self, settlement: Entity, flags: JobsPlanningInputDirtySettlementFlags) {
        if flags.is_empty() {
            return;
        }
        self.0.entry(settlement).or_default().merge(flags);
    }
}

#[derive(Resource, Debug, Default)]
pub struct PendingJobsPlanningInputDirtySettlements(
    BTreeMap<Entity, JobsPlanningInputDirtySettlementFlags>,
);

impl PendingJobsPlanningInputDirtySettlements {
    fn mark(&mut self, settlement: Entity, flags: JobsPlanningInputDirtySettlementFlags) {
        self.0.entry(settlement).or_default().merge(flags);
    }

    fn drain(&mut self) -> BTreeMap<Entity, JobsPlanningInputDirtySettlementFlags> {
        std::mem::take(&mut self.0)
    }
}

#[derive(SystemParam)]
pub struct JobsPlanningInputDirtyQueueing<'w, 's> {
    pending: Option<ResMut<'w, PendingJobsPlanningInputDirtySettlements>>,
    settlements: Query<'w, 's, (), With<Settlement>>,
    memberships: Query<'w, 's, &'static BelongsToSettlement>,
    citizens: Query<'w, 's, (), With<Citizen>>,
    construction_sites: Query<'w, 's, (), With<ConstructionSite>>,
    workstations: Query<'w, 's, (), With<WorkstationCapacity>>,
}

impl JobsPlanningInputDirtyQueueing<'_, '_> {
    #[cfg(test)]
    fn queue_settlement(&mut self, settlement: Entity) {
        if self.settlements.get(settlement).is_err() {
            return;
        }
        let Some(pending) = self.pending.as_deref_mut() else {
            return;
        };
        pending.mark(settlement, JobsPlanningInputDirtySettlementFlags::default());
    }

    fn queue_entities(&mut self, entities: impl IntoIterator<Item = Entity>) {
        let queued = entities
            .into_iter()
            .filter_map(|entity| self.settlement_and_dirty_flags_for_entity(entity))
            .collect::<Vec<_>>();
        let Some(pending) = self.pending.as_deref_mut() else {
            return;
        };
        for (settlement, flags) in queued {
            pending.mark(settlement, flags);
        }
    }

    fn drain(&mut self) -> BTreeMap<Entity, JobsPlanningInputDirtySettlementFlags> {
        self.pending.as_deref_mut().map_or_else(
            BTreeMap::new,
            PendingJobsPlanningInputDirtySettlements::drain,
        )
    }

    fn settlement_and_dirty_flags_for_entity(
        &self,
        entity: Entity,
    ) -> Option<(Entity, JobsPlanningInputDirtySettlementFlags)> {
        if self.settlements.get(entity).is_ok() {
            return Some((entity, JobsPlanningInputDirtySettlementFlags::default()));
        }
        let settlement = self
            .memberships
            .get(entity)
            .ok()
            .map(|belongs_to| belongs_to.settlement())?;
        let flags = if self.citizens.get(entity).is_ok() {
            JobsPlanningInputDirtySettlementFlags::citizen_changed()
        } else if self.construction_sites.get(entity).is_ok() {
            JobsPlanningInputDirtySettlementFlags::construction_site_changed()
        } else if self.workstations.get(entity).is_ok() {
            JobsPlanningInputDirtySettlementFlags::workstation_changed()
        } else {
            JobsPlanningInputDirtySettlementFlags::default()
        };
        Some((settlement, flags))
    }
}

pub fn queue_jobs_planning_inputs_dirty_entities(
    commands: &mut Commands,
    entities: impl IntoIterator<Item = Entity>,
) {
    let entities = entities.into_iter().collect::<Vec<_>>();
    if entities.is_empty() {
        return;
    }
    commands.queue(move |world: &mut World| {
        mark_jobs_planning_inputs_dirty_entities(world, entities.iter().copied());
    });
}

#[cfg(test)]
pub fn mark_jobs_planning_inputs_dirty_settlements(
    world: &mut World,
    settlements: impl IntoIterator<Item = Entity>,
) {
    let mut state = SystemState::<JobsPlanningInputDirtyQueueing>::new(world);
    let mut queueing = state.get_mut(world);
    for settlement in settlements {
        queueing.queue_settlement(settlement);
    }
}

pub fn mark_jobs_planning_inputs_dirty_entities(
    world: &mut World,
    entities: impl IntoIterator<Item = Entity>,
) {
    let mut state = SystemState::<JobsPlanningInputDirtyQueueing>::new(world);
    let mut queueing = state.get_mut(world);
    queueing.queue_entities(entities);
}

fn increment_jobs_planning_dirty_counter(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.increment_counter(JOBS_PLANNING_DIRTYING_GROUP, counter);
    }
}

fn record_jobs_planning_dirty_count(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
    amount: usize,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(
            JOBS_PLANNING_DIRTYING_GROUP,
            counter,
            u64::try_from(amount).unwrap_or(u64::MAX),
        );
    }
}

fn record_jobs_planning_dirty_mark(
    perf_collector: Option<&PerformanceCollector>,
    reason: SettlementSimulationDirtyReason,
    is_new_mark: bool,
) {
    if reason != SettlementSimulationDirtyReason::JobsPlanningInputs {
        return;
    }
    increment_jobs_planning_dirty_counter(perf_collector, "mark_attempts_total");
    if is_new_mark {
        increment_jobs_planning_dirty_counter(perf_collector, "newly_dirty_settlements_total");
    }
}

type ChangedSettlementPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Settlement>,
        Or<(
            Changed<GridPosition>,
            Changed<SettlementResourceTargets>,
            Changed<SettlementUnlockState>,
            Changed<SettlementLaborPriorities>,
        )>,
    ),
>;

#[cfg(not(test))]
type ChangedCitizenPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<Citizen>,
        Or<(
            Changed<BelongsToSettlement>,
            Changed<LifeState>,
            Changed<CitizenCapabilities>,
        )>,
    ),
>;

#[cfg(test)]
type ChangedCitizenPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<Citizen>,
        Or<(
            Changed<BelongsToSettlement>,
            Changed<LifeState>,
            Changed<CitizenCapabilities>,
            Changed<Inventory>,
        )>,
    ),
>;

#[cfg(not(test))]
type ChangedConstructionPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<ConstructionSite>,
        Or<(
            Added<ConstructionSite>,
            Changed<BelongsToSettlement>,
            Changed<GridPosition>,
            Changed<ConstructionTarget>,
        )>,
    ),
>;

#[cfg(test)]
type ChangedConstructionPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<ConstructionSite>,
        Or<(
            Added<ConstructionSite>,
            Changed<BelongsToSettlement>,
            Changed<GridPosition>,
            Changed<ConstructionTarget>,
            Changed<ConstructionMaterialRequirements>,
            Changed<Inventory>,
            Changed<RemainingConstructionWork>,
            Changed<ActiveBuilderLimit>,
            Changed<ActiveBuilders>,
        )>,
    ),
>;

#[cfg(not(test))]
type ChangedWorkstationPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<Building>,
        Or<(
            Added<WorkstationCapacity>,
            Changed<BelongsToSettlement>,
            Changed<WorkstationCapacity>,
            Changed<AllowedWorkstationRoutes>,
            Changed<WorkstationStationStockPolicy>,
            Changed<ActiveWorkstationWorkers>,
            Changed<WorkstationWorkbenchEntities>,
        )>,
    ),
>;

#[cfg(test)]
type ChangedWorkstationPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<Building>,
        Or<(
            Added<WorkstationCapacity>,
            Changed<BelongsToSettlement>,
            Changed<WorkstationCapacity>,
            Changed<AllowedWorkstationRoutes>,
            Changed<WorkstationStationStockPolicy>,
            Changed<ActiveWorkstationWorkers>,
            Changed<WorkstationBufferEntities>,
            Changed<WorkstationWorkbenchEntities>,
        )>,
    ),
>;

#[cfg(test)]
type ChangedWorkstationBufferPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static WorkstationBufferOwner,
    (
        Changed<Inventory>,
        Or<(With<WorkstationStationStock>, With<WorkstationOutputBuffer>)>,
    ),
>;

type ChangedWorkstationWorkbenchPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static WorkstationWorkbenchOwner,
    (
        With<WorkstationWorkbench>,
        Or<(
            Changed<Inventory>,
            Changed<WorkstationWorkbenchLifecycle>,
            Changed<WorkstationWorkbenchAssignment>,
        )>,
    ),
>;

type ChangedPublicStorageCapacityPlanningInputsQuery<'w, 's> =
    Query<'w, 's, &'static BelongsToSettlement, Changed<PublicStorageCapacity>>;

type ChangedFieldPlanningInputsQuery<'w, 's> = Query<
    'w,
    's,
    &'static BelongsToSettlement,
    (
        With<CultivatedField>,
        Or<(
            Added<CultivatedField>,
            Changed<BelongsToSettlement>,
            Changed<FieldCellStates>,
            Changed<FieldCrop>,
            Changed<FieldFootprint>,
            Changed<FieldLifecycleStage>,
            Changed<FieldSeasonalWorkState>,
            Changed<FieldHarvestState>,
        )>,
    ),
>;

fn mark_removed_membership_jobs_planning_dirty(
    entity: Entity,
    memberships: &Query<'_, '_, &BelongsToSettlement>,
    perf_collector: Option<&PerformanceCollector>,
    dirty: &mut Option<ResMut<SettlementSimulationDirtyFlags>>,
    dirty_settlements: &mut Option<ResMut<JobsPlanningInputDirtySettlements>>,
    dirty_flags: JobsPlanningInputDirtySettlementFlags,
) {
    let Ok(belongs_to) = memberships.get(entity) else {
        return;
    };
    let settlement = belongs_to.settlement();
    let Some(dirty) = dirty.as_deref_mut() else {
        return;
    };
    let is_new_mark = dirty.mark(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    );
    record_jobs_planning_dirty_mark(
        perf_collector,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
        is_new_mark,
    );
    if let Some(dirty_settlements) = dirty_settlements.as_deref_mut() {
        dirty_settlements.mark(settlement, dirty_flags);
    }
}

pub fn on_citizen_removed_mark_jobs_planning_inputs_dirty(
    trigger: On<Remove, Citizen>,
    memberships: Query<&BelongsToSettlement>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut dirty_settlements: Option<ResMut<JobsPlanningInputDirtySettlements>>,
) {
    mark_removed_membership_jobs_planning_dirty(
        trigger.entity,
        &memberships,
        perf_collector.as_ref().map(|collector| &collector.0),
        &mut dirty,
        &mut dirty_settlements,
        JobsPlanningInputDirtySettlementFlags::citizen_changed(),
    );
}

pub fn on_construction_site_removed_mark_jobs_planning_inputs_dirty(
    trigger: On<Remove, ConstructionSite>,
    memberships: Query<&BelongsToSettlement>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut dirty_settlements: Option<ResMut<JobsPlanningInputDirtySettlements>>,
) {
    mark_removed_membership_jobs_planning_dirty(
        trigger.entity,
        &memberships,
        perf_collector.as_ref().map(|collector| &collector.0),
        &mut dirty,
        &mut dirty_settlements,
        JobsPlanningInputDirtySettlementFlags::construction_site_changed(),
    );
}

pub fn on_workstation_capacity_removed_mark_jobs_planning_inputs_dirty(
    trigger: On<Remove, WorkstationCapacity>,
    memberships: Query<&BelongsToSettlement>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut dirty_settlements: Option<ResMut<JobsPlanningInputDirtySettlements>>,
) {
    mark_removed_membership_jobs_planning_dirty(
        trigger.entity,
        &memberships,
        perf_collector.as_ref().map(|collector| &collector.0),
        &mut dirty,
        &mut dirty_settlements,
        JobsPlanningInputDirtySettlementFlags::workstation_changed(),
    );
}

pub fn on_cultivated_field_removed_mark_jobs_planning_inputs_dirty(
    trigger: On<Remove, CultivatedField>,
    memberships: Query<&BelongsToSettlement>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut dirty_settlements: Option<ResMut<JobsPlanningInputDirtySettlements>>,
) {
    mark_removed_membership_jobs_planning_dirty(
        trigger.entity,
        &memberships,
        perf_collector.as_ref().map(|collector| &collector.0),
        &mut dirty,
        &mut dirty_settlements,
        JobsPlanningInputDirtySettlementFlags::field_changed(),
    );
}

pub fn on_public_storage_capacity_removed_mark_jobs_planning_inputs_dirty(
    trigger: On<Remove, PublicStorageCapacity>,
    memberships: Query<&BelongsToSettlement>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut dirty_settlements: Option<ResMut<JobsPlanningInputDirtySettlements>>,
) {
    mark_removed_membership_jobs_planning_dirty(
        trigger.entity,
        &memberships,
        perf_collector.as_ref().map(|collector| &collector.0),
        &mut dirty,
        &mut dirty_settlements,
        JobsPlanningInputDirtySettlementFlags::public_storage_capacity_changed(),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn mark_dirty_jobs_planning_inputs_from_simulation_changes(
    settlements: ChangedSettlementPlanningInputsQuery,
    citizens: ChangedCitizenPlanningInputsQuery,
    construction_sites: ChangedConstructionPlanningInputsQuery,
    workstations: ChangedWorkstationPlanningInputsQuery,
    public_storage_capacities: ChangedPublicStorageCapacityPlanningInputsQuery,
    fields: ChangedFieldPlanningInputsQuery,
    #[cfg(test)] workstation_buffers: ChangedWorkstationBufferPlanningInputsQuery,
    workstation_workbenches: ChangedWorkstationWorkbenchPlanningInputsQuery,
    workstation_owners: Query<&BelongsToSettlement>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut queued_dirty: JobsPlanningInputDirtyQueueing,
    mut dirtying: SettlementSimulationDirtying,
    mut dirty_settlements: ResMut<JobsPlanningInputDirtySettlements>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        JOBS_PLANNING_DIRTYING_GROUP,
        "mark_dirty_jobs_planning_inputs_from_simulation_changes",
    );
    let mut dirty_sources = queued_dirty.drain();
    for settlement in settlements.iter() {
        dirty_sources.entry(settlement).or_default();
    }
    for belongs_to in citizens.iter() {
        dirty_sources
            .entry(belongs_to.settlement())
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::citizen_changed());
    }
    for belongs_to in construction_sites.iter() {
        dirty_sources
            .entry(belongs_to.settlement())
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::construction_site_changed());
    }
    for belongs_to in workstations.iter() {
        dirty_sources
            .entry(belongs_to.settlement())
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::workstation_changed());
    }
    for belongs_to in public_storage_capacities.iter() {
        dirty_sources
            .entry(belongs_to.settlement())
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::public_storage_capacity_changed());
    }
    for belongs_to in fields.iter() {
        dirty_sources
            .entry(belongs_to.settlement())
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::field_changed());
    }
    #[cfg(test)]
    for owner in workstation_buffers.iter() {
        let Some(settlement) = workstation_owners
            .get(owner.workstation())
            .ok()
            .map(|belongs_to| belongs_to.settlement())
        else {
            continue;
        };
        dirty_sources
            .entry(settlement)
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::workstation_buffer_changed());
    }
    for owner in workstation_workbenches.iter() {
        let Some(settlement) = workstation_owners
            .get(owner.workstation())
            .ok()
            .map(|belongs_to| belongs_to.settlement())
        else {
            continue;
        };
        dirty_sources
            .entry(settlement)
            .or_default()
            .merge(JobsPlanningInputDirtySettlementFlags::workstation_buffer_changed());
    }

    for (&settlement, &flags) in &dirty_sources {
        dirtying.mark_settlement_dirty(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );
        dirty_settlements.mark(settlement, flags);
    }

    if !dirty_sources.is_empty() {
        increment_jobs_planning_dirty_counter(perf_collector, "runs");
        record_jobs_planning_dirty_count(
            perf_collector,
            "dirty_settlements_total",
            dirty_sources.len(),
        );
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    fn sorted_entities(entities: impl IntoIterator<Item = Entity>) -> Vec<Entity> {
        entities
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    #[test]
    fn simulation_dirty_flags_track_and_clear_reasons_per_settlement() {
        let mut world = World::new();
        let alpha = world.spawn_empty().id();
        let beta = world.spawn_empty().id();
        let mut dirty = SettlementSimulationDirtyFlags::default();

        dirty.mark(alpha, SettlementSimulationDirtyReason::StorageSummary);
        dirty.mark(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs);
        dirty.mark(beta, SettlementSimulationDirtyReason::JobsPlanningInputs);

        assert!(dirty.is_dirty(alpha, SettlementSimulationDirtyReason::StorageSummary));
        assert!(dirty.is_dirty(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert_eq!(
            dirty.reasons_for(alpha).collect::<Vec<_>>(),
            vec![
                SettlementSimulationDirtyReason::StorageSummary,
                SettlementSimulationDirtyReason::JobsPlanningInputs,
            ]
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::StorageSummary)
                .collect::<Vec<_>>(),
            vec![alpha]
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            sorted_entities([alpha, beta])
        );

        assert!(dirty.clear_reason(alpha, SettlementSimulationDirtyReason::StorageSummary));
        assert!(!dirty.is_dirty(alpha, SettlementSimulationDirtyReason::StorageSummary));
        assert!(dirty.is_dirty(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::StorageSummary)
                .collect::<Vec<_>>(),
            Vec::<Entity>::new()
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            sorted_entities([alpha, beta])
        );
        assert!(dirty.clear_reason(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs,));
        assert!(dirty.reasons_for(alpha).next().is_none());
        assert!(dirty.is_dirty(beta, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            sorted_entities([beta])
        );
    }

    #[test]
    fn simulation_dirty_flags_keep_reason_indexes_in_sync_for_mixed_marks_and_clears() {
        let mut world = World::new();
        let alpha = world.spawn_empty().id();
        let beta = world.spawn_empty().id();
        let gamma = world.spawn_empty().id();
        let mut dirty = SettlementSimulationDirtyFlags::default();

        assert!(dirty.mark(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert!(dirty.mark(alpha, SettlementSimulationDirtyReason::StorageSummary));
        assert!(dirty.mark(beta, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert!(dirty.mark(gamma, SettlementSimulationDirtyReason::StorageSummary));
        assert!(!dirty.mark(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));

        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            sorted_entities([alpha, beta])
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::StorageSummary)
                .collect::<Vec<_>>(),
            sorted_entities([alpha, gamma])
        );

        assert!(dirty.clear_reason(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert_eq!(
            dirty.reasons_for(alpha).collect::<Vec<_>>(),
            vec![SettlementSimulationDirtyReason::StorageSummary]
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            sorted_entities([beta])
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::StorageSummary)
                .collect::<Vec<_>>(),
            sorted_entities([alpha, gamma])
        );
        assert!(!dirty.clear_reason(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));

        assert!(dirty.clear_reason(beta, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            Vec::<Entity>::new()
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::StorageSummary)
                .collect::<Vec<_>>(),
            sorted_entities([alpha, gamma])
        );
        assert!(!dirty.clear_reason(beta, SettlementSimulationDirtyReason::JobsPlanningInputs));
    }

    #[test]
    fn simulation_dirty_flags_bulk_clear_reason_updates_both_indexes() {
        let mut world = World::new();
        let alpha = world.spawn_empty().id();
        let beta = world.spawn_empty().id();
        let gamma = world.spawn_empty().id();
        let mut dirty = SettlementSimulationDirtyFlags::default();

        dirty.mark(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs);
        dirty.mark(beta, SettlementSimulationDirtyReason::JobsPlanningInputs);
        dirty.mark(beta, SettlementSimulationDirtyReason::StorageSummary);
        dirty.mark(gamma, SettlementSimulationDirtyReason::StorageSummary);

        assert_eq!(
            dirty.clear_reason_for_settlements(
                SettlementSimulationDirtyReason::JobsPlanningInputs,
                [alpha, gamma, beta],
            ),
            2
        );
        assert!(!dirty.is_dirty(alpha, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert!(!dirty.is_dirty(beta, SettlementSimulationDirtyReason::JobsPlanningInputs));
        assert_eq!(
            dirty.reasons_for(beta).collect::<Vec<_>>(),
            vec![SettlementSimulationDirtyReason::StorageSummary]
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
                .collect::<Vec<_>>(),
            Vec::<Entity>::new()
        );
        assert_eq!(
            dirty
                .settlements_for(SettlementSimulationDirtyReason::StorageSummary)
                .collect::<Vec<_>>(),
            sorted_entities([beta, gamma])
        );
    }

    #[test]
    fn simulation_dirtying_maps_member_entities_back_to_their_settlement() {
        let mut world = World::new();
        world.init_resource::<SettlementSimulationDirtyFlags>();
        let settlement = world.spawn(Settlement).id();
        let member = world.spawn(BelongsToSettlement(settlement)).id();

        let mut system_state = SystemState::<SettlementSimulationDirtying>::new(&mut world);
        let mut dirtying = system_state.get_mut(&mut world);
        dirtying.mark_entities_dirty(
            [member],
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );

        let dirty = world.resource::<SettlementSimulationDirtyFlags>();
        assert!(dirty.is_dirty(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        ));
    }

    #[test]
    fn jobs_planning_dirty_queue_maps_member_entities_back_to_their_settlement() {
        let mut world = World::new();
        world.init_resource::<PendingJobsPlanningInputDirtySettlements>();
        let settlement = world.spawn(Settlement).id();
        let member = world.spawn(BelongsToSettlement(settlement)).id();

        mark_jobs_planning_inputs_dirty_entities(&mut world, [member]);

        let pending = world.resource::<PendingJobsPlanningInputDirtySettlements>();
        assert_eq!(
            pending.0.keys().copied().collect::<Vec<_>>(),
            vec![settlement]
        );
    }

    #[test]
    fn jobs_planning_dirty_queue_deduplicates_settlements() {
        let mut world = World::new();
        world.init_resource::<PendingJobsPlanningInputDirtySettlements>();
        let settlement = world.spawn(Settlement).id();
        let alpha = world.spawn(BelongsToSettlement(settlement)).id();
        let beta = world.spawn(BelongsToSettlement(settlement)).id();

        mark_jobs_planning_inputs_dirty_entities(&mut world, [alpha, beta, settlement]);

        let pending = world.resource::<PendingJobsPlanningInputDirtySettlements>();
        assert_eq!(
            pending.0.keys().copied().collect::<Vec<_>>(),
            vec![settlement]
        );
    }

    #[test]
    fn jobs_planning_dirty_queue_tracks_fragment_flags_for_member_rows() {
        let mut world = World::new();
        world.init_resource::<PendingJobsPlanningInputDirtySettlements>();
        let settlement = world.spawn(Settlement).id();
        let citizen = world.spawn((Citizen, BelongsToSettlement(settlement))).id();
        let site = world
            .spawn((ConstructionSite, BelongsToSettlement(settlement)))
            .id();

        mark_jobs_planning_inputs_dirty_entities(&mut world, [citizen, site]);

        let pending = world.resource::<PendingJobsPlanningInputDirtySettlements>();
        assert_eq!(
            pending.0.get(&settlement).copied(),
            Some(JobsPlanningInputDirtySettlementFlags {
                citizen: true,
                construction_site: true,
                workstation: false,
                workstation_buffer: false,
                field: false,
                public_storage_capacity: false,
            })
        );
    }
}
