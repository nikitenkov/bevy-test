pub use crate::gameplay::crafting::FoodRecipeChainBlockerKind;
use crate::gameplay::crafting::{
    FoodChainOutputKind, FoodRecipeChainPlanner, MAX_RECIPE_CHAIN_DEPTH, is_food_processing_input,
};
use crate::gameplay::farming::{CropCatalog, CropId, CropWorkKind, FieldLifecycleStage};
use crate::gameplay::settlement::{
    FoodAvailabilityProjectionContext, FoodAvailabilityWorkstationSnapshot,
    FoodSecurityProjectionContext, food_availability_projection, practical_food_security_blocker,
};
use crate::prelude::*;

mod resource;

pub use resource::{ResourceSink, SinkAwareDemand, SinkAwareDemandMap};

const DEFAULT_FOOD_MEAL_VALUE: u32 =
    crate::gameplay::economy::catalog::identity::ResourceConsumptionProfile::DEFAULT_MEAL_VALUE
        as u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FoodProcurementBucket {
    DirectEdibleHarvest,
    RenewableCropSurvival,
    RenewableStableRaw,
    FiniteStableRaw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodProcurementRequest {
    pub selector_key: &'static str,
    pub amount: u32,
    pub bucket: FoodProcurementBucket,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FoodDemandProjectionContext<'a> {
    pub protected_dual_use_amounts: Option<&'a BTreeMap<ResourceId, u32>>,
    pub unlock_state: Option<&'a SettlementUnlockState>,
    pub construction_catalog: Option<&'a ConstructionCatalog>,
    pub built_workstations: Option<&'a [BuildingContentId]>,
    pub workstations: &'a [FoodAvailabilityWorkstationSnapshot],
}

#[derive(Clone, Copy)]
pub struct FoodDemandBuildContext<'a> {
    pub economy_policy: &'a EconomyPolicy,
    pub resource_catalog: &'a ResourceCatalog,
    pub presentation_catalog: &'a ResourcePresentationCatalog,
    pub recipe_catalog: &'a RecipeCatalog,
    pub projection: FoodDemandProjectionContext<'a>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoodDemandSnapshot {
    pub direct_edible_owned: u32,
    pub total_direct_edible_owned: u32,
    pub direct_edible_target: u32,
    pub direct_edible_deficit: u32,
    pub stable_ready_owned: u32,
    pub stable_reserve_target: u32,
    pub stable_reserve_deficit: u32,
    pub practical_stable_convertible_owned: u32,
    pub practical_stable_convertible_meal_value: u32,
    pub emergency_fallback_active: bool,
    pub fresh_owned: u32,
    pub fresh_target: u32,
    pub fresh_deficit: u32,
    pub preserved_owned: u32,
    pub preserved_target: u32,
    pub preserved_deficit: u32,
    pub stranded_output_ready_owned: u32,
    pub pending_ready_to_unload_owned: u32,
    pub emergency_owned: u32,
    pub survival_owned: u32,
    pub survival_target: u32,
    pub survival_deficit: u32,
    recipe_runs: HashMap<RecipeId, u32>,
    recipe_coverage_map: HashMap<RecipeId, (u32, u32)>,
    recipe_source_usage_by_output: HashMap<(FoodDemandOutputKind, ResourceId), u32>,
    chain_blockers: Vec<FoodRecipeChainBlockerInfo>,
}

impl FoodDemandSnapshot {
    pub fn recipe_runs(&self, recipe: RecipeId) -> u32 {
        self.recipe_runs.get(&recipe).copied().unwrap_or_default()
    }

    pub fn total_recipe_runs(&self) -> u32 {
        self.recipe_runs
            .values()
            .copied()
            .fold(0, u32::saturating_add)
    }

    pub fn recipe_coverage(&self, recipe: RecipeId) -> Option<(u32, u32)> {
        self.recipe_coverage_map.get(&recipe).copied()
    }

    pub fn chain_blockers(&self) -> &[FoodRecipeChainBlockerInfo] {
        &self.chain_blockers
    }

    pub fn recipe_source_usage(&self, resource: ResourceId) -> u32 {
        self.recipe_source_usage_by_output
            .get(&(FoodDemandOutputKind::Fresh, resource))
            .copied()
            .unwrap_or_default()
            .saturating_add(
                self.recipe_source_usage_by_output
                    .get(&(FoodDemandOutputKind::Preserved, resource))
                    .copied()
                    .unwrap_or_default(),
            )
    }

    pub fn recipe_source_usage_for_output(
        &self,
        resource: ResourceId,
        output_kind: FoodDemandOutputKind,
    ) -> u32 {
        self.recipe_source_usage_by_output
            .get(&(output_kind, resource))
            .copied()
            .unwrap_or_default()
    }

    pub fn procurement_requests(&self) -> [FoodProcurementRequest; 4] {
        let fresh_conversion_coverage =
            self.total_recipe_source_usage_for_output(FoodDemandOutputKind::Fresh);
        let preserved_conversion_coverage =
            self.total_recipe_source_usage_for_output(FoodDemandOutputKind::Preserved);
        [
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::FRESH_HARVEST_FOOD,
                amount: self.direct_edible_deficit,
                bucket: FoodProcurementBucket::DirectEdibleHarvest,
            },
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::RENEWABLE_CROP_FOOD,
                amount: self
                    .renewable_crop_survival_demand()
                    .saturating_sub(fresh_conversion_coverage),
                bucket: FoodProcurementBucket::RenewableCropSurvival,
            },
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::RENEWABLE_RAW_FOOD,
                amount: self
                    .stable_reserve_deficit
                    .saturating_sub(preserved_conversion_coverage),
                bucket: FoodProcurementBucket::RenewableStableRaw,
            },
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::FINITE_RAW_FOOD,
                amount: self
                    .stable_reserve_deficit
                    .saturating_sub(preserved_conversion_coverage),
                bucket: FoodProcurementBucket::FiniteStableRaw,
            },
        ]
    }

    pub fn finite_raw_stable_reserve_demand(&self) -> u32 {
        self.procurement_request(FoodProcurementBucket::FiniteStableRaw)
            .amount
    }

    pub fn renewable_crop_survival_demand(&self) -> u32 {
        self.survival_deficit
            .saturating_sub(self.direct_edible_deficit)
    }

    fn total_recipe_source_usage_for_output(&self, output_kind: FoodDemandOutputKind) -> u32 {
        self.recipe_source_usage_by_output
            .iter()
            .filter(|((kind, _resource), _amount)| *kind == output_kind)
            .map(|((_kind, _resource), amount)| *amount)
            .fold(0, u32::saturating_add)
    }

    fn procurement_request(&self, bucket: FoodProcurementBucket) -> FoodProcurementRequest {
        self.procurement_requests()
            .into_iter()
            .find(|request| request.bucket == bucket)
            .expect("food demand snapshot should expose every procurement bucket")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeedDemandFieldRow {
    pub crop: CropId,
    pub area: u32,
    pub lifecycle_stage: FieldLifecycleStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropSeedDemand {
    pub seed_resource: ResourceId,
    pub required_amount: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResourceSeedDemand {
    pub required_amount: u32,
    pub public_amount: u32,
    pub food_protected_amount: u32,
    pub reserved_amount: u32,
    pub outstanding_amount: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedDemandSnapshot {
    by_crop: BTreeMap<CropId, CropSeedDemand>,
    by_resource: BTreeMap<ResourceId, ResourceSeedDemand>,
    recipe_runs: HashMap<RecipeId, u32>,
    recipe_coverage_map: HashMap<RecipeId, (u32, u32)>,
    chain_blockers: Vec<RecipeChainBlockerInfo>,
}

impl SeedDemandSnapshot {
    pub fn crop(&self, crop: CropId) -> Option<&CropSeedDemand> {
        self.by_crop.get(&crop)
    }

    pub fn resource(&self, resource: ResourceId) -> Option<&ResourceSeedDemand> {
        self.by_resource.get(&resource)
    }

    pub fn crop_demands(&self) -> impl Iterator<Item = (CropId, &CropSeedDemand)> + '_ {
        self.by_crop.iter().map(|(crop, demand)| (*crop, demand))
    }

    pub fn resource_demands(&self) -> impl Iterator<Item = (ResourceId, &ResourceSeedDemand)> + '_ {
        self.by_resource
            .iter()
            .map(|(resource, demand)| (*resource, demand))
    }

    pub fn recipe_runs(&self, recipe: RecipeId) -> u32 {
        self.recipe_runs.get(&recipe).copied().unwrap_or_default()
    }

    pub fn total_recipe_runs(&self) -> u32 {
        self.recipe_runs
            .values()
            .copied()
            .fold(0, u32::saturating_add)
    }

    pub fn recipe_coverage(&self, recipe: RecipeId) -> Option<(u32, u32)> {
        self.recipe_coverage_map.get(&recipe).copied()
    }

    pub fn chain_blockers(&self) -> &[RecipeChainBlockerInfo] {
        &self.chain_blockers
    }

    pub fn required_for_crop(&self, crop: CropId) -> u32 {
        self.crop(crop)
            .map(|demand| demand.required_amount)
            .unwrap_or_default()
    }

    pub fn required_for_resource(&self, resource: ResourceId) -> u32 {
        self.resource(resource)
            .map(|demand| demand.required_amount)
            .unwrap_or_default()
    }

    pub fn outstanding_for_resource(&self, resource: ResourceId) -> u32 {
        self.resource(resource)
            .map(|demand| demand.outstanding_amount)
            .unwrap_or_default()
    }

    pub fn reserved_for_resource(&self, resource: ResourceId) -> u32 {
        self.resource(resource)
            .map(|demand| demand.reserved_amount)
            .unwrap_or_default()
    }

    pub fn food_protected_for_resource(&self, resource: ResourceId) -> u32 {
        self.resource(resource)
            .map(|demand| demand.food_protected_amount)
            .unwrap_or_default()
    }

    pub fn public_available_for_seed(&self, resource: ResourceId) -> u32 {
        self.resource(resource)
            .map(|demand| {
                demand
                    .public_amount
                    .saturating_sub(demand.food_protected_amount)
            })
            .unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.by_crop.is_empty() && self.by_resource.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FoodDemandOutputKind {
    Fresh,
    Preserved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodRecipeChainBlockerInfo {
    pub output_kind: FoodDemandOutputKind,
    pub source_resource: Option<ResourceId>,
    pub next_recipe: Option<RecipeId>,
    pub blocker: FoodRecipeChainBlockerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeChainBlockerInfo {
    pub target_resource: ResourceId,
    pub source_resource: Option<ResourceId>,
    pub next_recipe: Option<RecipeId>,
    pub blocker: FoodRecipeChainBlockerKind,
}

#[derive(Debug, Clone, Copy)]
pub struct SeedDemandChainContext<'a> {
    pub summary: &'a SettlementStorageSummary,
    pub food_demand: &'a FoodDemandSnapshot,
    pub recipe_catalog: &'a RecipeCatalog,
}

pub fn derive_target_deficits(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
) -> BTreeMap<ResourceId, u32> {
    resource_targets
        .iter()
        .filter_map(|(resource, target)| {
            let owned = summary
                .get(resource)
                .map(|resource_summary| resource_summary.total_owned)
                .unwrap_or_default();
            let deficit = target.saturating_sub(owned);
            (deficit > 0).then_some((resource, deficit))
        })
        .collect()
}

fn seed_demand_requirements(
    fields: &[SeedDemandFieldRow],
    current_season: Season,
    crop_catalog: &CropCatalog,
) -> (BTreeMap<CropId, CropSeedDemand>, BTreeMap<ResourceId, u32>) {
    let mut by_crop = BTreeMap::new();
    let mut required_by_resource = BTreeMap::new();

    for field in fields {
        let Some(definition) = crop_catalog.try_definition(field.crop) else {
            continue;
        };
        let Some(sowing) = definition.work_step(CropWorkKind::Sowing) else {
            continue;
        };
        if field.area == 0
            || !matches!(
                field.lifecycle_stage,
                FieldLifecycleStage::Fallow | FieldLifecycleStage::Prepared
            )
            || !sowing.seasons.contains(&current_season)
        {
            continue;
        }

        let required_amount = field
            .area
            .saturating_mul(u32::from(definition.seed_per_cell));
        if required_amount == 0 {
            continue;
        }

        by_crop
            .entry(field.crop)
            .and_modify(|demand: &mut CropSeedDemand| {
                demand.required_amount = demand.required_amount.saturating_add(required_amount);
            })
            .or_insert(CropSeedDemand {
                seed_resource: definition.seed_resource,
                required_amount,
            });
        required_by_resource
            .entry(definition.seed_resource)
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(required_amount))
            .or_insert(required_amount);
    }

    (by_crop, required_by_resource)
}

pub fn build_protected_seed_amounts(
    fields: &[SeedDemandFieldRow],
    current_season: Season,
    public_amounts: &BTreeMap<ResourceId, u32>,
    seed_reservations: &BTreeMap<ResourceId, u32>,
    crop_catalog: &CropCatalog,
) -> BTreeMap<ResourceId, u32> {
    let (_by_crop, required_by_resource) =
        seed_demand_requirements(fields, current_season, crop_catalog);
    let resources = required_by_resource
        .keys()
        .copied()
        .chain(seed_reservations.keys().copied())
        .collect::<BTreeSet<_>>();

    resources
        .into_iter()
        .filter_map(|resource| {
            let required_amount = required_by_resource
                .get(&resource)
                .copied()
                .unwrap_or_default();
            let public_amount = public_amounts.get(&resource).copied().unwrap_or_default();
            let reserved_amount = seed_reservations
                .get(&resource)
                .copied()
                .unwrap_or_default();
            let public_protected_amount = required_amount
                .saturating_sub(reserved_amount)
                .min(public_amount);
            let protected_amount = reserved_amount
                .saturating_add(public_protected_amount)
                .min(public_amount.saturating_add(reserved_amount));
            (protected_amount > 0).then_some((resource, protected_amount))
        })
        .collect()
}

pub fn build_seed_demand_snapshot(
    fields: &[SeedDemandFieldRow],
    current_season: Season,
    public_amounts: &BTreeMap<ResourceId, u32>,
    seed_reservations: &BTreeMap<ResourceId, u32>,
    crop_catalog: &CropCatalog,
    chain_context: SeedDemandChainContext<'_>,
) -> SeedDemandSnapshot {
    let (by_crop, required_by_resource) =
        seed_demand_requirements(fields, current_season, crop_catalog);

    let by_resource: BTreeMap<_, _> = required_by_resource
        .into_iter()
        .map(|(resource, required_amount)| {
            let public_amount = public_amounts.get(&resource).copied().unwrap_or_default();
            let food_protected_amount = chain_context
                .food_demand
                .recipe_source_usage(resource)
                .min(public_amount);
            let reserved_amount = seed_reservations
                .get(&resource)
                .copied()
                .unwrap_or_default();
            let covered_amount = public_amount
                .saturating_sub(food_protected_amount)
                .saturating_add(reserved_amount);
            (
                resource,
                ResourceSeedDemand {
                    required_amount,
                    public_amount,
                    food_protected_amount,
                    reserved_amount,
                    outstanding_amount: required_amount.saturating_sub(covered_amount),
                },
            )
        })
        .collect();

    let mut used_sources: HashMap<_, _> = chain_context
        .summary
        .iter()
        .filter_map(|(resource, _)| {
            let used = chain_context.food_demand.recipe_source_usage(resource);
            (used > 0).then_some((resource, used))
        })
        .collect();
    let mut recipe_runs = HashMap::new();
    let mut recipe_coverage_map = HashMap::new();
    let mut chain_blockers = Vec::new();

    for (target_resource, demand) in &by_resource {
        if demand.outstanding_amount == 0 {
            continue;
        }

        let target_plan = build_recipe_runs_for_target_resource_deficit(
            chain_context.summary,
            *target_resource,
            demand.outstanding_amount,
            &used_sources,
            chain_context.recipe_catalog,
        );

        for (resource, amount) in target_plan.source_usage {
            *used_sources.entry(resource).or_default() += amount;
        }
        for (recipe, runs) in target_plan.recipe_runs {
            *recipe_runs.entry(recipe).or_default() += runs;
            recipe_coverage_map
                .entry(recipe)
                .and_modify(|coverage: &mut (u32, u32)| {
                    coverage.0 = coverage.0.saturating_add(
                        demand
                            .public_amount
                            .saturating_sub(demand.food_protected_amount)
                            .saturating_add(demand.reserved_amount)
                            .min(demand.required_amount),
                    );
                    coverage.1 = coverage.1.saturating_add(demand.required_amount);
                })
                .or_insert((
                    demand
                        .public_amount
                        .saturating_sub(demand.food_protected_amount)
                        .saturating_add(demand.reserved_amount)
                        .min(demand.required_amount),
                    demand.required_amount,
                ));
        }
        chain_blockers.extend(target_plan.chain_blockers);
    }

    SeedDemandSnapshot {
        by_crop,
        by_resource,
        recipe_runs,
        recipe_coverage_map,
        chain_blockers,
    }
}

fn build_recipe_coverage_map(
    fresh_meal_value_owned: u32,
    fresh_meal_value_target: u32,
    preserved_meal_value_owned: u32,
    preserved_meal_value_target: u32,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> HashMap<RecipeId, (u32, u32)> {
    let mut map = HashMap::new();
    for (recipe, definition) in recipe_catalog.entries() {
        for output in definition.outputs {
            if resource_catalog.has_semantic(output.resource, resource_semantics::FRESH_EDIBLE) {
                map.insert(recipe, (fresh_meal_value_owned, fresh_meal_value_target));
                break;
            } else if resource_catalog
                .has_semantic(output.resource, resource_semantics::PRESERVED_EDIBLE)
            {
                map.insert(
                    recipe,
                    (preserved_meal_value_owned, preserved_meal_value_target),
                );
                break;
            }
        }
    }
    map
}

impl From<FoodChainOutputKind> for FoodDemandOutputKind {
    fn from(value: FoodChainOutputKind) -> Self {
        match value {
            FoodChainOutputKind::Fresh => Self::Fresh,
            FoodChainOutputKind::Preserved => Self::Preserved,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecipeChainDirectPlan {
    recipe: RecipeId,
    demand_units_per_run: u32,
    source_units_per_run: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecipeChainTransform {
    next_resource: ResourceId,
    recipe: RecipeId,
    source_units_per_run: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecipeChainPlan {
    next_recipe: RecipeId,
    demand_units_per_run: u32,
    source_units_per_run: u32,
    hops: usize,
}

#[derive(Debug, Default)]
struct FoodRecipeRunPlan {
    recipe_runs: HashMap<RecipeId, u32>,
    recipe_source_usage_by_output: HashMap<(FoodDemandOutputKind, ResourceId), u32>,
    chain_blockers: Vec<FoodRecipeChainBlockerInfo>,
}

impl FoodRecipeRunPlan {
    fn record_source_usage(
        &mut self,
        output_kind: FoodDemandOutputKind,
        resource: ResourceId,
        amount: u32,
    ) {
        if amount == 0 {
            return;
        }

        *self
            .recipe_source_usage_by_output
            .entry((output_kind, resource))
            .or_default() += amount;
    }
}

#[derive(Clone, Copy)]
struct FoodRecipeRunPlanningContext<'a> {
    resource_catalog: &'a ResourceCatalog,
    presentation_catalog: &'a ResourcePresentationCatalog,
    recipe_catalog: &'a RecipeCatalog,
    projection: FoodDemandProjectionContext<'a>,
}

#[derive(Debug, Default)]
struct TargetResourceRecipeRunPlan {
    recipe_runs: HashMap<RecipeId, u32>,
    source_usage: HashMap<ResourceId, u32>,
    chain_blockers: Vec<RecipeChainBlockerInfo>,
}

struct RecipeChainSearch<'a> {
    direct_map: &'a HashMap<ResourceId, Vec<RecipeChainDirectPlan>>,
    transform_map: &'a HashMap<ResourceId, Vec<RecipeChainTransform>>,
}

fn build_target_resource_direct_recipe_map(
    target_resource: ResourceId,
    recipe_catalog: &RecipeCatalog,
) -> HashMap<ResourceId, Vec<RecipeChainDirectPlan>> {
    let mut map = HashMap::new();

    for (recipe, definition) in recipe_catalog.entries() {
        if definition.inputs.len() != 1 {
            continue;
        }
        let input = definition.inputs[0];
        if input.amount == 0 || input.resource == target_resource {
            continue;
        }
        let output_amount = definition
            .outputs
            .iter()
            .filter(|output| output.resource == target_resource)
            .map(|output| output.amount)
            .sum::<u32>();
        if output_amount == 0 {
            continue;
        }

        map.entry(input.resource)
            .or_insert_with(Vec::new)
            .push(RecipeChainDirectPlan {
                recipe,
                demand_units_per_run: output_amount,
                source_units_per_run: input.amount,
            });
    }

    map
}

fn build_target_resource_transform_map(
    target_resource: ResourceId,
    recipe_catalog: &RecipeCatalog,
) -> HashMap<ResourceId, Vec<RecipeChainTransform>> {
    let upstream_sources = upstream_sources_for_target_resource(target_resource, recipe_catalog);
    let mut map = HashMap::new();

    for (recipe, definition) in recipe_catalog.entries() {
        if definition.inputs.len() != 1 || definition.outputs.len() != 1 {
            continue;
        }
        let input = definition.inputs[0];
        let output = definition.outputs[0];
        if input.amount == 0
            || output.amount != 1
            || input.resource == output.resource
            || output.resource == target_resource
            || !upstream_sources.contains(&input.resource)
            || !upstream_sources.contains(&output.resource)
        {
            continue;
        }

        map.entry(input.resource)
            .or_insert_with(Vec::new)
            .push(RecipeChainTransform {
                next_resource: output.resource,
                recipe,
                source_units_per_run: input.amount,
            });
    }

    map
}

fn upstream_sources_for_target_resource(
    target_resource: ResourceId,
    recipe_catalog: &RecipeCatalog,
) -> BTreeSet<ResourceId> {
    let mut reachable_outputs = BTreeSet::from([target_resource]);
    let mut upstream_sources = BTreeSet::new();

    let max_source_discovery_hops = recipe_catalog.entries().count().max(1);
    for _ in 0..max_source_discovery_hops {
        let mut changed = false;
        for (_recipe, definition) in recipe_catalog.entries() {
            if definition.inputs.len() != 1 || definition.outputs.len() != 1 {
                continue;
            }
            let input = definition.inputs[0];
            let output = definition.outputs[0];
            if input.amount == 0
                || output.amount != 1
                || input.resource == output.resource
                || !reachable_outputs.contains(&output.resource)
            {
                continue;
            }

            changed |= upstream_sources.insert(input.resource);
            changed |= reachable_outputs.insert(input.resource);
        }
        if !changed {
            break;
        }
    }

    upstream_sources.remove(&target_resource);
    upstream_sources
}

impl RecipeChainSearch<'_> {
    fn choose_plan(
        &self,
        resource: ResourceId,
        remaining_depth: usize,
        visited: &mut Vec<ResourceId>,
    ) -> Result<RecipeChainPlan, FoodRecipeChainBlockerKind> {
        if remaining_depth == 0 {
            return Err(FoodRecipeChainBlockerKind::NoViableChain);
        }

        if visited.contains(&resource) {
            return Err(FoodRecipeChainBlockerKind::CyclicChain);
        }

        visited.push(resource);
        let mut candidates = Vec::new();
        let mut saw_ambiguous = false;
        let mut saw_cycle = false;
        let mut saw_zero_meal = false;

        if let Some(recipes) = self.direct_map.get(&resource) {
            for direct in recipes {
                if direct.demand_units_per_run == 0 || direct.source_units_per_run == 0 {
                    saw_zero_meal = true;
                    continue;
                }

                candidates.push(RecipeChainPlan {
                    next_recipe: direct.recipe,
                    demand_units_per_run: direct.demand_units_per_run,
                    source_units_per_run: direct.source_units_per_run,
                    hops: 1,
                });
            }
        }

        if let Some(transforms) = self.transform_map.get(&resource) {
            for transform in transforms {
                if transform.source_units_per_run == 0 {
                    saw_zero_meal = true;
                    continue;
                }
                match self.choose_plan(
                    transform.next_resource,
                    remaining_depth.saturating_sub(1),
                    visited,
                ) {
                    Ok(plan) => candidates.push(RecipeChainPlan {
                        next_recipe: transform.recipe,
                        demand_units_per_run: plan.demand_units_per_run,
                        source_units_per_run: transform.source_units_per_run,
                        hops: plan.hops + 1,
                    }),
                    Err(FoodRecipeChainBlockerKind::AmbiguousChain) => saw_ambiguous = true,
                    Err(FoodRecipeChainBlockerKind::CyclicChain) => saw_cycle = true,
                    Err(FoodRecipeChainBlockerKind::ZeroMealValueOutput) => saw_zero_meal = true,
                    Err(
                        FoodRecipeChainBlockerKind::MissingInputs
                        | FoodRecipeChainBlockerKind::NoViableChain,
                    ) => {}
                }
            }
        }

        visited.pop();

        if candidates.is_empty() {
            return Err(if saw_ambiguous {
                FoodRecipeChainBlockerKind::AmbiguousChain
            } else if saw_zero_meal {
                FoodRecipeChainBlockerKind::ZeroMealValueOutput
            } else if saw_cycle {
                FoodRecipeChainBlockerKind::CyclicChain
            } else {
                FoodRecipeChainBlockerKind::NoViableChain
            });
        }

        let min_hops = candidates
            .iter()
            .map(|candidate| candidate.hops)
            .min()
            .unwrap();
        let best_candidates: Vec<_> = candidates
            .into_iter()
            .filter(|candidate| candidate.hops == min_hops)
            .collect();
        if best_candidates.len() > 1 {
            return Err(FoodRecipeChainBlockerKind::AmbiguousChain);
        }

        Ok(best_candidates[0])
    }
}

// Food recipe pressure comes from missing cooked/preserved outputs. Owned raw inputs cap how much
// of that deficit can be processed right now; they do not create demand by themselves.
fn build_food_recipe_runs_for_output_deficits(
    summary: &SettlementStorageSummary,
    fresh_meal_value_deficit: u32,
    preserved_meal_value_deficit: u32,
    allow_last_resort_processing: bool,
    context: FoodRecipeRunPlanningContext<'_>,
) -> FoodRecipeRunPlan {
    let chain_planner =
        FoodRecipeChainPlanner::new(context.resource_catalog, context.recipe_catalog);
    let mut remaining_fresh_meal_value = fresh_meal_value_deficit;
    let mut remaining_preserved_meal_value = preserved_meal_value_deficit;
    let mut plan = FoodRecipeRunPlan::default();

    for resource in context
        .presentation_catalog
        .source_mix_resources()
        .filter(|resource| is_food_processing_input(*resource, context.resource_catalog))
    {
        if !allow_last_resort_processing
            && context
                .resource_catalog
                .has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE)
        {
            continue;
        }

        let owned = summary.get(resource).map_or(0, |resource_summary| {
            let protected_amount = context
                .projection
                .protected_dual_use_amounts
                .and_then(|amounts| amounts.get(&resource).copied())
                .unwrap_or_default()
                .min(resource_summary.total_owned);
            resource_summary
                .total_owned
                .saturating_sub(protected_amount)
        });
        let fresh_plan = chain_planner.choose_plan(resource, FoodChainOutputKind::Fresh);
        let fresh_source_units = match fresh_plan {
            Ok(chain) => {
                if practical_food_security_blocker(
                    &chain_planner,
                    context.recipe_catalog,
                    FoodSecurityProjectionContext {
                        living_population: 0,
                        recipe_catalog: Some(context.recipe_catalog),
                        economy_policy: None,
                        protected_dual_use_amounts: context.projection.protected_dual_use_amounts,
                        unlock_state: context.projection.unlock_state,
                        construction_catalog: context.projection.construction_catalog,
                        built_workstations: context.projection.built_workstations,
                    },
                    resource,
                    FoodChainOutputKind::Fresh,
                )
                .is_some()
                {
                    0
                } else {
                    let runs = (owned / chain.source_units_per_run)
                        .min(remaining_fresh_meal_value.div_ceil(chain.meal_value_per_run));
                    remaining_fresh_meal_value = remaining_fresh_meal_value
                        .saturating_sub(runs.saturating_mul(chain.meal_value_per_run));
                    if runs > 0 {
                        *plan.recipe_runs.entry(chain.next_recipe).or_default() += runs;
                        plan.record_source_usage(
                            FoodDemandOutputKind::Fresh,
                            resource,
                            runs.saturating_mul(chain.source_units_per_run),
                        );
                    }
                    runs.saturating_mul(chain.source_units_per_run)
                }
            }
            Err(blocker) => {
                if owned > 0 && remaining_fresh_meal_value > 0 {
                    plan.chain_blockers.push(FoodRecipeChainBlockerInfo {
                        output_kind: FoodChainOutputKind::Fresh.into(),
                        source_resource: Some(resource),
                        next_recipe: None,
                        blocker,
                    });
                }
                0
            }
        };

        let preserved_plan = chain_planner.choose_plan(resource, FoodChainOutputKind::Preserved);
        match preserved_plan {
            Ok(chain) => {
                if practical_food_security_blocker(
                    &chain_planner,
                    context.recipe_catalog,
                    FoodSecurityProjectionContext {
                        living_population: 0,
                        recipe_catalog: Some(context.recipe_catalog),
                        economy_policy: None,
                        protected_dual_use_amounts: context.projection.protected_dual_use_amounts,
                        unlock_state: context.projection.unlock_state,
                        construction_catalog: context.projection.construction_catalog,
                        built_workstations: context.projection.built_workstations,
                    },
                    resource,
                    FoodChainOutputKind::Preserved,
                )
                .is_none()
                {
                    let runs = (owned.saturating_sub(fresh_source_units)
                        / chain.source_units_per_run)
                        .min(remaining_preserved_meal_value.div_ceil(chain.meal_value_per_run));
                    remaining_preserved_meal_value = remaining_preserved_meal_value
                        .saturating_sub(runs.saturating_mul(chain.meal_value_per_run));
                    if runs > 0 {
                        *plan.recipe_runs.entry(chain.next_recipe).or_default() += runs;
                        plan.record_source_usage(
                            FoodDemandOutputKind::Preserved,
                            resource,
                            runs.saturating_mul(chain.source_units_per_run),
                        );
                    }
                }
            }
            Err(blocker) => {
                if owned > fresh_source_units && remaining_preserved_meal_value > 0 {
                    plan.chain_blockers.push(FoodRecipeChainBlockerInfo {
                        output_kind: FoodChainOutputKind::Preserved.into(),
                        source_resource: Some(resource),
                        next_recipe: None,
                        blocker,
                    });
                }
            }
        }
    }

    if remaining_fresh_meal_value > 0 {
        plan.chain_blockers.push(FoodRecipeChainBlockerInfo {
            output_kind: FoodDemandOutputKind::Fresh,
            source_resource: None,
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::MissingInputs,
        });
    }
    if remaining_preserved_meal_value > 0 {
        plan.chain_blockers.push(FoodRecipeChainBlockerInfo {
            output_kind: FoodDemandOutputKind::Preserved,
            source_resource: None,
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::MissingInputs,
        });
    }

    plan
}

fn build_recipe_runs_for_target_resource_deficit(
    summary: &SettlementStorageSummary,
    target_resource: ResourceId,
    target_deficit: u32,
    reserved_source_usage: &HashMap<ResourceId, u32>,
    recipe_catalog: &RecipeCatalog,
) -> TargetResourceRecipeRunPlan {
    let direct_map = build_target_resource_direct_recipe_map(target_resource, recipe_catalog);
    let transform_map = build_target_resource_transform_map(target_resource, recipe_catalog);
    let source_resources = upstream_sources_for_target_resource(target_resource, recipe_catalog);
    let chain_search = RecipeChainSearch {
        direct_map: &direct_map,
        transform_map: &transform_map,
    };
    let mut remaining_target_deficit = target_deficit;
    let mut plan = TargetResourceRecipeRunPlan::default();

    for source_resource in source_resources {
        if remaining_target_deficit == 0 {
            break;
        }

        let owned = summary
            .get(source_resource)
            .map_or(0, |resource_summary| resource_summary.total_owned);
        let already_reserved = reserved_source_usage
            .get(&source_resource)
            .copied()
            .unwrap_or_default()
            .saturating_add(
                plan.source_usage
                    .get(&source_resource)
                    .copied()
                    .unwrap_or_default(),
            );
        let available = owned.saturating_sub(already_reserved);
        if available == 0 {
            continue;
        }

        match chain_search.choose_plan(source_resource, MAX_RECIPE_CHAIN_DEPTH, &mut Vec::new()) {
            Ok(chain) => {
                let runs = (available / chain.source_units_per_run)
                    .min(remaining_target_deficit.div_ceil(chain.demand_units_per_run));
                if runs == 0 {
                    continue;
                }

                remaining_target_deficit = remaining_target_deficit
                    .saturating_sub(runs.saturating_mul(chain.demand_units_per_run));
                *plan.recipe_runs.entry(chain.next_recipe).or_default() += runs;
                *plan.source_usage.entry(source_resource).or_default() +=
                    runs.saturating_mul(chain.source_units_per_run);
            }
            Err(blocker) => {
                plan.chain_blockers.push(RecipeChainBlockerInfo {
                    target_resource,
                    source_resource: Some(source_resource),
                    next_recipe: None,
                    blocker,
                });
            }
        }
    }

    if remaining_target_deficit > 0 {
        plan.chain_blockers.push(RecipeChainBlockerInfo {
            target_resource,
            source_resource: None,
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::MissingInputs,
        });
    }

    plan
}

pub fn build_food_demand_snapshot(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
    living_population: u32,
    economy_policy: &EconomyPolicy,
    resource_catalog: &ResourceCatalog,
    presentation_catalog: &ResourcePresentationCatalog,
    recipe_catalog: &RecipeCatalog,
) -> FoodDemandSnapshot {
    build_food_demand_snapshot_with_context(
        summary,
        resource_targets,
        living_population,
        FoodDemandBuildContext {
            economy_policy,
            resource_catalog,
            presentation_catalog,
            recipe_catalog,
            projection: FoodDemandProjectionContext::default(),
        },
    )
}

pub fn build_food_demand_snapshot_with_context(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
    living_population: u32,
    context: FoodDemandBuildContext<'_>,
) -> FoodDemandSnapshot {
    let food_plan = derive_food_reserve_plan(resource_targets, living_population);
    let food_security = FoodSecurityProjectionContext {
        living_population,
        recipe_catalog: Some(context.recipe_catalog),
        economy_policy: Some(context.economy_policy),
        protected_dual_use_amounts: context.projection.protected_dual_use_amounts,
        unlock_state: context.projection.unlock_state,
        construction_catalog: context.projection.construction_catalog,
        built_workstations: context.projection.built_workstations,
    };
    let availability = food_availability_projection(
        summary,
        context.resource_catalog,
        FoodAvailabilityProjectionContext {
            food_security,
            workstations: context.projection.workstations,
        },
    );
    let direct_edible_deficit = food_plan
        .fresh_meal_value_target
        .saturating_sub(availability.fetchable_ready_meal_value)
        .div_ceil(DEFAULT_FOOD_MEAL_VALUE);
    let stable_reserve_deficit = food_plan
        .preserved_meal_value_target
        .saturating_sub(availability.fetchable_stable_ready_meal_value)
        .div_ceil(DEFAULT_FOOD_MEAL_VALUE);
    let survival_owned = availability
        .total_owned_ready_meal_value
        .saturating_add(availability.emergency_meal_value)
        .div_ceil(DEFAULT_FOOD_MEAL_VALUE);
    let survival_deficit = food_plan
        .total_meal_value_target
        .saturating_sub(
            availability
                .total_owned_ready_meal_value
                .saturating_add(availability.emergency_meal_value),
        )
        .div_ceil(DEFAULT_FOOD_MEAL_VALUE);
    let recipe_run_plan = build_food_recipe_runs_for_output_deficits(
        summary,
        food_plan
            .fresh_meal_value_target
            .saturating_sub(availability.fetchable_ready_meal_value),
        food_plan
            .preserved_meal_value_target
            .saturating_sub(availability.fetchable_stable_ready_meal_value),
        availability.fetchable_ready_owned == 0,
        FoodRecipeRunPlanningContext {
            resource_catalog: context.resource_catalog,
            presentation_catalog: context.presentation_catalog,
            recipe_catalog: context.recipe_catalog,
            projection: context.projection,
        },
    );

    let recipe_coverage_map = build_recipe_coverage_map(
        availability.fetchable_ready_meal_value,
        food_plan.fresh_meal_value_target,
        availability.fetchable_stable_ready_meal_value,
        food_plan.preserved_meal_value_target,
        context.resource_catalog,
        context.recipe_catalog,
    );

    FoodDemandSnapshot {
        direct_edible_owned: availability.fetchable_ready_owned,
        total_direct_edible_owned: availability.total_owned_ready_owned,
        direct_edible_target: food_plan.fresh_edible_target,
        direct_edible_deficit,
        stable_ready_owned: availability.fetchable_stable_ready_owned,
        stable_reserve_target: food_plan.preserved_edible_target,
        stable_reserve_deficit,
        practical_stable_convertible_owned: availability.practical_stable_convertible_owned,
        practical_stable_convertible_meal_value: availability
            .practical_stable_convertible_meal_value,
        emergency_fallback_active: availability.emergency_owned > 0,
        fresh_owned: availability.fetchable_ready_owned,
        fresh_target: food_plan.fresh_edible_target,
        fresh_deficit: direct_edible_deficit,
        preserved_owned: availability.fetchable_stable_ready_owned,
        preserved_target: food_plan.preserved_edible_target,
        preserved_deficit: stable_reserve_deficit,
        stranded_output_ready_owned: availability.stranded_output_ready_owned,
        pending_ready_to_unload_owned: availability.pending_ready_to_unload_owned,
        emergency_owned: availability.emergency_owned,
        survival_owned,
        survival_target: food_plan.total_edible_target,
        survival_deficit,
        recipe_runs: recipe_run_plan.recipe_runs,
        recipe_coverage_map,
        recipe_source_usage_by_output: recipe_run_plan.recipe_source_usage_by_output,
        chain_blockers: recipe_run_plan.chain_blockers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::gameplay::crafting::{
        AuthoredRecipeDefinitionAsset, AuthoredResourceAmountAsset, RecipeCatalogAsset,
    };
    use crate::gameplay::economy::catalog::assets::{
        ResourceCatalogAsset, ResourceDefinitionAsset,
    };
    use crate::gameplay::economy::test_support::{ResourceDefinitionAssetTestExt, resource_asset};
    use crate::gameplay::farming::CropCatalog;

    fn summary_with(entries: &[(ResourceId, u32)]) -> SettlementStorageSummary {
        let mut summary = SettlementStorageSummary::default();
        for (resource, total_owned) in entries {
            summary.set(
                *resource,
                ResourceSummary {
                    total_owned: *total_owned,
                    fetchable_public: *total_owned,
                    reserved_or_committed: 0,
                },
            );
        }
        summary
    }

    fn summary_with_details(entries: &[(ResourceId, u32, u32, u32)]) -> SettlementStorageSummary {
        let mut summary = SettlementStorageSummary::default();
        for (resource, total_owned, fetchable_public, reserved_or_committed) in entries {
            summary.set(
                *resource,
                ResourceSummary {
                    total_owned: *total_owned,
                    fetchable_public: *fetchable_public,
                    reserved_or_committed: *reserved_or_committed,
                    ..ResourceSummary::default()
                },
            );
        }
        summary
    }

    fn authored_food_snapshot(
        entries: &[(ResourceId, u32)],
        reserve_days: u32,
        living_population: u32,
    ) -> FoodDemandSnapshot {
        authored_food_snapshot_with_context(
            entries,
            reserve_days,
            living_population,
            FoodDemandProjectionContext::default(),
        )
    }

    fn authored_food_snapshot_with_context(
        entries: &[(ResourceId, u32)],
        reserve_days: u32,
        living_population: u32,
        context: FoodDemandProjectionContext<'_>,
    ) -> FoodDemandSnapshot {
        let summary = summary_with(entries);
        authored_food_snapshot_from_summary_with_context(
            &summary,
            reserve_days,
            living_population,
            context,
        )
    }

    fn authored_food_snapshot_from_summary_with_context(
        summary: &SettlementStorageSummary,
        reserve_days: u32,
        living_population: u32,
        context: FoodDemandProjectionContext<'_>,
    ) -> FoodDemandSnapshot {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(reserve_days);

        build_food_demand_snapshot_with_context(
            summary,
            &targets,
            living_population,
            FoodDemandBuildContext {
                economy_policy: &economy_policy,
                resource_catalog: &resource_catalog,
                presentation_catalog: &presentation_catalog,
                recipe_catalog: &recipe_catalog,
                projection: context,
            },
        )
    }

    fn inventory_with(entries: &[(ResourceId, u32)]) -> Inventory {
        let mut inventory = Inventory::default();
        for (resource, amount) in entries {
            inventory.add_stable(*resource, *amount);
        }
        inventory
    }

    fn workstation_food_snapshot(
        output_entries: &[(ResourceId, u32)],
        ready_to_unload_entries: &[(u8, &[(ResourceId, u32)])],
    ) -> FoodAvailabilityWorkstationSnapshot {
        FoodAvailabilityWorkstationSnapshot {
            buffers: crate::gameplay::construction::workstation::WorkstationBuffers::new(
                Inventory::default(),
                inventory_with(output_entries),
            ),
            reserved_output: BTreeMap::new(),
            workbenches: ready_to_unload_entries
                .iter()
                .map(|(slot, entries)| {
                    crate::gameplay::construction::workstation::WorkstationWorkbenchSnapshot {
                        entity: Entity::from_bits(u64::from(*slot) + 1),
                        slot: *slot,
                        lifecycle:
                            crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                        assignment: None,
                        inventory: inventory_with(entries),
                        unattended_process: None,
                    }
                })
                .collect(),
        }
    }

    fn authored_seed_snapshot(
        fields: &[SeedDemandFieldRow],
        current_season: Season,
        public_amounts: &[(ResourceId, u32)],
        seed_reservations: &[(ResourceId, u32)],
    ) -> (CropCatalog, SeedDemandSnapshot) {
        authored_seed_snapshot_with_summary(
            fields,
            current_season,
            public_amounts,
            seed_reservations,
            public_amounts,
            &FoodDemandSnapshot::default(),
        )
    }

    fn authored_seed_snapshot_with_summary(
        fields: &[SeedDemandFieldRow],
        current_season: Season,
        public_amounts: &[(ResourceId, u32)],
        seed_reservations: &[(ResourceId, u32)],
        summary_entries: &[(ResourceId, u32)],
        food_demand: &FoodDemandSnapshot,
    ) -> (CropCatalog, SeedDemandSnapshot) {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(summary_entries);
        let snapshot = build_seed_demand_snapshot(
            fields,
            current_season,
            &public_amounts.iter().copied().collect(),
            &seed_reservations.iter().copied().collect(),
            &crop_catalog,
            SeedDemandChainContext {
                summary: &summary,
                food_demand,
                recipe_catalog: &recipe_catalog,
            },
        );
        (crop_catalog, snapshot)
    }

    fn authored_protected_seed_amounts(
        fields: &[SeedDemandFieldRow],
        current_season: Season,
        public_amounts: &[(ResourceId, u32)],
        seed_reservations: &[(ResourceId, u32)],
    ) -> BTreeMap<ResourceId, u32> {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let crop_catalog = CropCatalog::load_from_assets(&resource_catalog).unwrap();
        build_protected_seed_amounts(
            fields,
            current_season,
            &public_amounts.iter().copied().collect(),
            &seed_reservations.iter().copied().collect(),
            &crop_catalog,
        )
    }

    fn procurement_request(
        snapshot: &FoodDemandSnapshot,
        bucket: FoodProcurementBucket,
    ) -> FoodProcurementRequest {
        snapshot
            .procurement_requests()
            .into_iter()
            .find(|request| request.bucket == bucket)
            .expect("food demand snapshot should expose every procurement bucket")
    }

    fn synthetic_resource_catalog(resources: Vec<ResourceDefinitionAsset>) -> ResourceCatalog {
        ResourceCatalog::from_asset(ResourceCatalogAsset { resources }).unwrap()
    }

    fn source_mix_input_resource(id: &str, label: &str, order: u16) -> ResourceDefinitionAsset {
        resource_asset(id, label, ResourceFamily::from_authored_key("food"))
            .with_semantics(&["raw_ingredient"])
            .with_ui(ResourceUiPresentation {
                source_mix_order: Some(order),
                ..default()
            })
    }

    fn intermediate_input_resource(id: &str, label: &str) -> ResourceDefinitionAsset {
        resource_asset(id, label, ResourceFamily::from_authored_key("food"))
            .with_semantics(&["raw_ingredient"])
    }

    fn fresh_output_resource(id: &str, label: &str) -> ResourceDefinitionAsset {
        resource_asset(id, label, ResourceFamily::from_authored_key("food"))
            .with_semantics(&["fresh_edible"])
    }

    fn recipe_asset(
        id: &str,
        inputs: &[(&str, u32)],
        outputs: &[(&str, u32)],
    ) -> AuthoredRecipeDefinitionAsset {
        AuthoredRecipeDefinitionAsset {
            id: id.to_string(),
            label: id.replace('_', " "),
            compact_label: None,
            unlock: None,
            workstation_routes: vec![],
            workstation_execution_mode: None,
            inputs: inputs
                .iter()
                .map(|(resource, amount)| AuthoredResourceAmountAsset {
                    resource: (*resource).to_string(),
                    amount: *amount,
                })
                .collect(),
            outputs: outputs
                .iter()
                .map(|(resource, amount)| AuthoredResourceAmountAsset {
                    resource: (*resource).to_string(),
                    amount: *amount,
                })
                .collect(),
            work_duration: GameTimeDuration::from_hours_f32(1.0),
            portable_work_duration: Some(GameTimeDuration::from_hours_f32(1.0)),
            ..Default::default()
        }
    }

    fn synthetic_recipe_catalog(
        resource_catalog: &ResourceCatalog,
        recipes: Vec<AuthoredRecipeDefinitionAsset>,
    ) -> RecipeCatalog {
        RecipeCatalog::from_asset(RecipeCatalogAsset { recipes }, resource_catalog).unwrap()
    }

    #[test]
    fn build_seed_demand_snapshot_is_empty_without_fields() {
        let barley_grain = test_id("barley_grain");
        let food_demand = authored_food_snapshot(&[(barley_grain, 4)], 3, 2);
        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[],
            Season::Spring,
            &[(barley_grain, 4)],
            &[],
            &[(barley_grain, 4)],
            &food_demand,
        );

        assert!(snapshot.is_empty());
        assert_eq!(snapshot.required_for_resource(barley_grain), 0);
        assert_eq!(snapshot.food_protected_for_resource(barley_grain), 0);
    }

    #[test]
    fn build_seed_demand_snapshot_tracks_one_unsown_barley_field() {
        let resource = test_id("barley_grain");
        let (crop_catalog, snapshot) = authored_seed_snapshot(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Fallow,
            }],
            Season::Spring,
            &[],
            &[],
        );
        let barley = crop_catalog.resolve("barley").unwrap();

        assert_eq!(snapshot.required_for_crop(barley), 4);
        assert_eq!(snapshot.required_for_resource(resource), 4);
        assert_eq!(snapshot.outstanding_for_resource(resource), 4);
    }

    #[test]
    fn build_seed_demand_snapshot_accumulates_multiple_fields() {
        let resource = test_id("barley_grain");
        let (crop_catalog, snapshot) = authored_seed_snapshot(
            &[
                SeedDemandFieldRow {
                    crop: CropId::from_authored_key("barley"),
                    area: 2,
                    lifecycle_stage: FieldLifecycleStage::Fallow,
                },
                SeedDemandFieldRow {
                    crop: CropId::from_authored_key("barley"),
                    area: 3,
                    lifecycle_stage: FieldLifecycleStage::Prepared,
                },
            ],
            Season::Spring,
            &[],
            &[],
        );
        let barley = crop_catalog.resolve("barley").unwrap();

        assert_eq!(snapshot.required_for_crop(barley), 5);
        assert_eq!(snapshot.required_for_resource(resource), 5);
        assert_eq!(snapshot.outstanding_for_resource(resource), 5);
    }

    #[test]
    fn build_seed_demand_snapshot_ignores_already_sown_fields() {
        let resource = test_id("barley_grain");
        let (_crop_catalog, snapshot) = authored_seed_snapshot(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Sown,
            }],
            Season::Spring,
            &[],
            &[],
        );

        assert_eq!(snapshot.required_for_resource(resource), 0);
        assert_eq!(snapshot.outstanding_for_resource(resource), 0);
    }

    #[test]
    fn build_seed_demand_snapshot_ignores_out_of_season_fields() {
        let resource = test_id("barley_grain");
        let (_crop_catalog, snapshot) = authored_seed_snapshot(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Fallow,
            }],
            Season::Autumn,
            &[],
            &[],
        );

        assert_eq!(snapshot.required_for_resource(resource), 0);
        assert_eq!(snapshot.outstanding_for_resource(resource), 0);
    }

    #[test]
    fn build_seed_demand_snapshot_ignores_invalid_fields() {
        let resource = test_id("barley_grain");
        let (_crop_catalog, snapshot) = authored_seed_snapshot(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("unknown_crop"),
                area: 0,
                lifecycle_stage: FieldLifecycleStage::Fallow,
            }],
            Season::Spring,
            &[],
            &[],
        );

        assert_eq!(snapshot.required_for_resource(resource), 0);
        assert!(snapshot.is_empty());
    }

    #[test]
    fn build_seed_demand_snapshot_reduces_outstanding_by_public_stock() {
        let resource = test_id("barley_grain");
        let (_crop_catalog, snapshot) = authored_seed_snapshot(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(resource, 3)],
            &[],
        );

        assert_eq!(snapshot.required_for_resource(resource), 4);
        assert_eq!(snapshot.resource(resource).unwrap().public_amount, 3);
        assert_eq!(snapshot.outstanding_for_resource(resource), 1);
    }

    #[test]
    fn build_seed_demand_snapshot_reduces_outstanding_by_existing_seed_reservations() {
        let resource = test_id("barley_grain");
        let (_crop_catalog, snapshot) = authored_seed_snapshot(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(resource, 1)],
            &[(resource, 2)],
        );

        assert_eq!(snapshot.required_for_resource(resource), 4);
        assert_eq!(snapshot.reserved_for_resource(resource), 2);
        assert_eq!(snapshot.outstanding_for_resource(resource), 1);
    }

    #[test]
    fn build_protected_seed_amounts_is_empty_without_sowing_pressure_or_reservations() {
        assert!(authored_protected_seed_amounts(&[], Season::Spring, &[], &[]).is_empty());
    }

    #[test]
    fn build_protected_seed_amounts_caps_protection_when_grain_is_below_seed_reserve() {
        let barley_grain = test_id("barley_grain");
        let protected = authored_protected_seed_amounts(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 3)],
            &[],
        );

        assert_eq!(protected.get(&barley_grain), Some(&3));
    }

    #[test]
    fn build_protected_seed_amounts_leaves_surplus_grain_above_seed_reserve() {
        let barley_grain = test_id("barley_grain");
        let protected = authored_protected_seed_amounts(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 10)],
            &[],
        );

        assert_eq!(protected.get(&barley_grain), Some(&4));
    }

    #[test]
    fn build_protected_seed_amounts_include_existing_seed_reservations() {
        let barley_grain = test_id("barley_grain");
        let protected = authored_protected_seed_amounts(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 8)],
            &[(barley_grain, 2)],
        );

        assert_eq!(protected.get(&barley_grain), Some(&4));
    }

    #[test]
    fn build_seed_demand_snapshot_leaves_surplus_grain_available_after_food() {
        let barley_grain = test_id("barley_grain");
        let food_demand = authored_food_snapshot(&[(barley_grain, 8)], 3, 2);

        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 8)],
            &[],
            &[(barley_grain, 8)],
            &food_demand,
        );

        assert_eq!(snapshot.required_for_resource(barley_grain), 4);
        assert_eq!(snapshot.resource(barley_grain).unwrap().public_amount, 8);
        assert_eq!(snapshot.food_protected_for_resource(barley_grain), 4);
        assert_eq!(snapshot.public_available_for_seed(barley_grain), 4);
        assert_eq!(snapshot.outstanding_for_resource(barley_grain), 0);
    }

    #[test]
    fn build_seed_demand_snapshot_protects_grain_for_starvation_food() {
        let barley_grain = test_id("barley_grain");
        let food_demand = authored_food_snapshot(&[(barley_grain, 4)], 3, 2);

        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 4)],
            &[],
            &[(barley_grain, 4)],
            &food_demand,
        );

        assert_eq!(snapshot.required_for_resource(barley_grain), 4);
        assert_eq!(snapshot.food_protected_for_resource(barley_grain), 4);
        assert_eq!(snapshot.public_available_for_seed(barley_grain), 0);
        assert_eq!(snapshot.outstanding_for_resource(barley_grain), 4);
    }

    #[test]
    fn build_seed_demand_snapshot_allocates_mixed_grain_and_sheaves_deterministically() {
        let barley_grain = test_id("barley_grain");
        let barley_sheaf = test_id("barley_sheaf");
        let food_demand = authored_food_snapshot(&[(barley_grain, 2), (barley_sheaf, 6)], 3, 2);

        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 2)],
            &[],
            &[(barley_grain, 2), (barley_sheaf, 6)],
            &food_demand,
        );

        assert_eq!(food_demand.recipe_source_usage(barley_grain), 2);
        assert_eq!(food_demand.recipe_source_usage(barley_sheaf), 2);
        assert_eq!(snapshot.food_protected_for_resource(barley_grain), 2);
        assert_eq!(snapshot.public_available_for_seed(barley_grain), 0);
        assert_eq!(snapshot.outstanding_for_resource(barley_grain), 4);
        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            4
        );
        assert!(snapshot.chain_blockers().is_empty());
    }

    #[test]
    fn build_seed_demand_snapshot_routes_barley_seed_pressure_into_threshing() {
        let barley_grain = test_id("barley_grain");
        let barley_sheaf = test_id("barley_sheaf");
        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[],
            &[],
            &[(barley_sheaf, 4)],
            &FoodDemandSnapshot::default(),
        );

        assert_eq!(snapshot.outstanding_for_resource(barley_grain), 4);
        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            4
        );
        assert_eq!(snapshot.total_recipe_runs(), 4);
        assert!(snapshot.chain_blockers().is_empty());
    }

    #[test]
    fn build_seed_demand_snapshot_adds_to_food_chain_without_reusing_sheaves() {
        let barley_sheaf = test_id("barley_sheaf");
        let food_demand = authored_food_snapshot(&[(barley_sheaf, 6)], 3, 2);

        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[],
            &[],
            &[(barley_sheaf, 6)],
            &food_demand,
        );

        assert_eq!(
            food_demand.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            4
        );
        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            2
        );
        assert!(snapshot.chain_blockers().contains(&RecipeChainBlockerInfo {
            target_resource: test_id("barley_grain"),
            source_resource: None,
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::MissingInputs,
        }));
    }

    #[test]
    fn build_seed_demand_snapshot_uses_remaining_sheaves_after_food_when_available() {
        let barley_sheaf = test_id("barley_sheaf");
        let food_demand = authored_food_snapshot(&[(barley_sheaf, 8)], 3, 2);

        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[],
            &[],
            &[(barley_sheaf, 8)],
            &food_demand,
        );

        assert_eq!(
            food_demand
                .recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
                .saturating_add(
                    snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
                ),
            8
        );
        assert!(snapshot.chain_blockers().is_empty());
    }

    #[test]
    fn build_seed_demand_snapshot_caps_threshing_by_available_sheaves() {
        let barley_sheaf = test_id("barley_sheaf");
        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[],
            &[],
            &[(barley_sheaf, 2)],
            &FoodDemandSnapshot::default(),
        );

        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            2
        );
        assert!(snapshot.chain_blockers().contains(&RecipeChainBlockerInfo {
            target_resource: test_id("barley_grain"),
            source_resource: None,
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::MissingInputs,
        }));
    }

    #[test]
    fn derive_target_deficits_only_reports_positive_gaps() {
        let summary = summary_with(&[
            (test_id("wooden_harpoon"), 1),
            (test_id("primitive_knife"), 1),
        ]);
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("wooden_harpoon"), 1);
        targets.set(test_id("primitive_knife"), 3);
        targets.set(test_id("stone"), 0);

        let deficits = derive_target_deficits(&summary, &targets);

        assert_eq!(deficits.get(&test_id("primitive_knife")), Some(&2));
        assert_eq!(deficits.get(&test_id("wooden_harpoon")), None);
        assert_eq!(deficits.get(&test_id("stone")), None);
    }

    #[test]
    fn build_food_demand_snapshot_tracks_food_pressure_and_recipe_capacity() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(&[
            (test_id("berries"), 1),
            (test_id("cooked_fish"), 2),
            (test_id("dried_meat"), 1),
            (test_id("raw_fish"), 3),
            (test_id("raw_meat"), 2),
        ]);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let snapshot = build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        assert_eq!(snapshot.direct_edible_owned, 4);
        assert_eq!(snapshot.direct_edible_target, 4);
        assert_eq!(snapshot.direct_edible_deficit, 0);
        assert_eq!(snapshot.stable_ready_owned, 1);
        assert_eq!(snapshot.stable_reserve_target, 2);
        assert_eq!(snapshot.stable_reserve_deficit, 1);
        assert_eq!(snapshot.practical_stable_convertible_owned, 0);
        assert!(!snapshot.emergency_fallback_active);
        assert_eq!(snapshot.fresh_owned, 4);
        assert_eq!(snapshot.fresh_target, 4);
        assert_eq!(snapshot.fresh_deficit, 0);
        assert_eq!(snapshot.preserved_owned, 1);
        assert_eq!(snapshot.preserved_target, 2);
        assert_eq!(snapshot.preserved_deficit, 1);
        assert_eq!(snapshot.emergency_owned, 0);
        assert_eq!(snapshot.survival_owned, 4);
        assert_eq!(snapshot.survival_target, 6);
        assert_eq!(snapshot.survival_deficit, 2);
        assert_eq!(snapshot.recipe_runs(COOK_FISH), 0);
        assert_eq!(snapshot.recipe_runs(DRY_FISH), 1);
        assert_eq!(snapshot.recipe_runs(COOK_MEAT), 0);
        assert_eq!(snapshot.recipe_runs(DRY_MEAT), 0);
    }

    #[test]
    fn build_food_demand_snapshot_tracks_raw_fish_usage_by_output_purpose() {
        let snapshot = authored_food_snapshot(&[(test_id("raw_fish"), 6)], 3, 2);

        assert_eq!(snapshot.recipe_runs(COOK_FISH), 4);
        assert_eq!(snapshot.recipe_runs(DRY_FISH), 2);
        assert_eq!(
            snapshot
                .recipe_source_usage_for_output(test_id("raw_fish"), FoodDemandOutputKind::Fresh,),
            4
        );
        assert_eq!(
            snapshot.recipe_source_usage_for_output(
                test_id("raw_fish"),
                FoodDemandOutputKind::Preserved,
            ),
            2
        );
        assert_eq!(snapshot.recipe_source_usage(test_id("raw_fish")), 6);
    }

    #[test]
    fn build_food_demand_snapshot_routes_barley_grain_into_porridge_processing() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(&[(test_id("barley_grain"), 6)]);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let snapshot = build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        let barley_recipe = crate::gameplay::crafting::test_recipe_id("cook_barley_porridge");

        assert_eq!(snapshot.recipe_runs(COOK_FISH), 0);
        assert_eq!(snapshot.recipe_runs(COOK_MEAT), 0);
        assert_eq!(snapshot.recipe_runs(DRY_FISH), 0);
        assert_eq!(snapshot.recipe_runs(DRY_MEAT), 0);
        assert_eq!(snapshot.recipe_runs(barley_recipe), 4);
        assert_eq!(
            snapshot.recipe_source_usage_for_output(
                test_id("barley_grain"),
                FoodDemandOutputKind::Fresh,
            ),
            4
        );
        assert_eq!(
            snapshot.recipe_source_usage_for_output(
                test_id("barley_grain"),
                FoodDemandOutputKind::Preserved,
            ),
            0
        );
        assert_eq!(snapshot.recipe_source_usage(test_id("barley_grain")), 4);
        assert_eq!(snapshot.fresh_owned, 0);
        assert_eq!(snapshot.preserved_owned, 0);
        assert_eq!(snapshot.emergency_owned, 0);
        assert_eq!(snapshot.survival_owned, 0);
        assert_eq!(snapshot.survival_target, 6);
        assert_eq!(snapshot.survival_deficit, 6);
    }

    #[test]
    fn build_food_demand_snapshot_routes_barley_sheaves_into_threshing_only() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(&[(test_id("barley_sheaf"), 6)]);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let snapshot = build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        let thresh_recipe = crate::gameplay::crafting::test_recipe_id("thresh_barley_sheaves");
        let porridge_recipe = crate::gameplay::crafting::test_recipe_id("cook_barley_porridge");

        assert_eq!(snapshot.recipe_runs(thresh_recipe), 4);
        assert_eq!(snapshot.recipe_runs(porridge_recipe), 0);
        assert_eq!(
            snapshot.recipe_source_usage_for_output(
                test_id("barley_sheaf"),
                FoodDemandOutputKind::Fresh,
            ),
            4
        );
        assert_eq!(
            snapshot.recipe_source_usage_for_output(
                test_id("barley_sheaf"),
                FoodDemandOutputKind::Preserved,
            ),
            0
        );
        assert_eq!(snapshot.recipe_source_usage(test_id("barley_sheaf")), 4);
    }

    #[test]
    fn build_food_demand_snapshot_splits_grain_and_sheaf_pressure_by_stage() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(&[(test_id("barley_grain"), 2), (test_id("barley_sheaf"), 6)]);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let snapshot = build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        let thresh_recipe = crate::gameplay::crafting::test_recipe_id("thresh_barley_sheaves");
        let porridge_recipe = crate::gameplay::crafting::test_recipe_id("cook_barley_porridge");

        assert_eq!(snapshot.recipe_runs(porridge_recipe), 2);
        assert_eq!(snapshot.recipe_runs(thresh_recipe), 2);
    }

    #[test]
    fn build_food_demand_snapshot_preserves_last_resort_sheaves_while_normal_food_remains() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(&[(test_id("berries"), 4), (test_id("barley_sheaf"), 6)]);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let snapshot = build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            0
        );
    }

    #[test]
    fn food_recipe_run_plan_reports_missing_inputs_when_no_source_resources_are_owned() {
        let resource_catalog = synthetic_resource_catalog(vec![
            source_mix_input_resource("grain_root", "Grain Root", 0),
            fresh_output_resource("grain_meal", "Grain Meal"),
        ]);
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);
        let recipe_catalog = synthetic_recipe_catalog(
            &resource_catalog,
            vec![recipe_asset(
                "cook_grain_meal",
                &[("grain_root", 1)],
                &[("grain_meal", 1)],
            )],
        );

        let plan = build_food_recipe_runs_for_output_deficits(
            &SettlementStorageSummary::default(),
            DEFAULT_FOOD_MEAL_VALUE,
            0,
            true,
            FoodRecipeRunPlanningContext {
                resource_catalog: &resource_catalog,
                presentation_catalog: &presentation_catalog,
                recipe_catalog: &recipe_catalog,
                projection: FoodDemandProjectionContext::default(),
            },
        );

        assert!(plan.recipe_runs.is_empty());
        assert!(plan.chain_blockers.contains(&FoodRecipeChainBlockerInfo {
            output_kind: FoodDemandOutputKind::Fresh,
            source_resource: None,
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::MissingInputs,
        }));
    }

    #[test]
    fn food_recipe_run_plan_reports_ambiguous_equal_priority_chains() {
        let resource_catalog = synthetic_resource_catalog(vec![
            source_mix_input_resource("grain_root", "Grain Root", 0),
            intermediate_input_resource("grain_mid_a", "Grain Mid A"),
            intermediate_input_resource("grain_mid_b", "Grain Mid B"),
            fresh_output_resource("grain_meal_a", "Grain Meal A"),
            fresh_output_resource("grain_meal_b", "Grain Meal B"),
        ]);
        let root = resource_catalog.resolve("grain_root").unwrap();
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);
        let recipe_catalog = synthetic_recipe_catalog(
            &resource_catalog,
            vec![
                recipe_asset("refine_root_a", &[("grain_root", 1)], &[("grain_mid_a", 1)]),
                recipe_asset("refine_root_b", &[("grain_root", 1)], &[("grain_mid_b", 1)]),
                recipe_asset("cook_mid_a", &[("grain_mid_a", 1)], &[("grain_meal_a", 1)]),
                recipe_asset("cook_mid_b", &[("grain_mid_b", 1)], &[("grain_meal_b", 1)]),
            ],
        );
        let summary = summary_with(&[(root, 4)]);

        let plan = build_food_recipe_runs_for_output_deficits(
            &summary,
            DEFAULT_FOOD_MEAL_VALUE,
            0,
            true,
            FoodRecipeRunPlanningContext {
                resource_catalog: &resource_catalog,
                presentation_catalog: &presentation_catalog,
                recipe_catalog: &recipe_catalog,
                projection: FoodDemandProjectionContext::default(),
            },
        );

        assert!(plan.recipe_runs.is_empty());
        assert!(plan.chain_blockers.contains(&FoodRecipeChainBlockerInfo {
            output_kind: FoodDemandOutputKind::Fresh,
            source_resource: Some(root),
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::AmbiguousChain,
        }));
    }

    #[test]
    fn food_recipe_run_plan_reports_cyclic_chains() {
        let resource_catalog = synthetic_resource_catalog(vec![
            source_mix_input_resource("grain_root", "Grain Root", 0),
            intermediate_input_resource("grain_mid", "Grain Mid"),
        ]);
        let root = resource_catalog.resolve("grain_root").unwrap();
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);
        let recipe_catalog = synthetic_recipe_catalog(
            &resource_catalog,
            vec![
                recipe_asset("loop_forward", &[("grain_root", 1)], &[("grain_mid", 1)]),
                recipe_asset("loop_back", &[("grain_mid", 1)], &[("grain_root", 1)]),
            ],
        );
        let summary = summary_with(&[(root, 4)]);

        let plan = build_food_recipe_runs_for_output_deficits(
            &summary,
            DEFAULT_FOOD_MEAL_VALUE,
            0,
            true,
            FoodRecipeRunPlanningContext {
                resource_catalog: &resource_catalog,
                presentation_catalog: &presentation_catalog,
                recipe_catalog: &recipe_catalog,
                projection: FoodDemandProjectionContext::default(),
            },
        );

        assert!(plan.recipe_runs.is_empty());
        assert!(plan.chain_blockers.contains(&FoodRecipeChainBlockerInfo {
            output_kind: FoodDemandOutputKind::Fresh,
            source_resource: Some(root),
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::CyclicChain,
        }));
    }

    #[test]
    fn food_recipe_run_plan_reports_zero_meal_value_outputs() {
        let resource_catalog = synthetic_resource_catalog(vec![
            source_mix_input_resource("grain_root", "Grain Root", 0),
            fresh_output_resource("grain_meal", "Grain Meal"),
        ]);
        let root = resource_catalog.resolve("grain_root").unwrap();
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);
        let recipe_catalog = synthetic_recipe_catalog(
            &resource_catalog,
            vec![recipe_asset(
                "cook_empty_meal",
                &[("grain_root", 1)],
                &[("grain_meal", 0)],
            )],
        );
        let summary = summary_with(&[(root, 4)]);

        let plan = build_food_recipe_runs_for_output_deficits(
            &summary,
            DEFAULT_FOOD_MEAL_VALUE,
            0,
            true,
            FoodRecipeRunPlanningContext {
                resource_catalog: &resource_catalog,
                presentation_catalog: &presentation_catalog,
                recipe_catalog: &recipe_catalog,
                projection: FoodDemandProjectionContext::default(),
            },
        );

        assert!(plan.recipe_runs.is_empty());
        assert!(plan.chain_blockers.contains(&FoodRecipeChainBlockerInfo {
            output_kind: FoodDemandOutputKind::Fresh,
            source_resource: Some(root),
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::ZeroMealValueOutput,
        }));
    }

    #[test]
    fn target_resource_recipe_run_plan_reports_no_viable_chain_when_depth_is_exceeded() {
        let resource_catalog = synthetic_resource_catalog(vec![
            intermediate_input_resource("seed_root", "Seed Root"),
            intermediate_input_resource("seed_mid_1", "Seed Mid 1"),
            intermediate_input_resource("seed_mid_2", "Seed Mid 2"),
            intermediate_input_resource("seed_mid_3", "Seed Mid 3"),
            intermediate_input_resource("seed_mid_4", "Seed Mid 4"),
            intermediate_input_resource("seed_mid_5", "Seed Mid 5"),
            intermediate_input_resource("seed_target", "Seed Target"),
        ]);
        let root = resource_catalog.resolve("seed_root").unwrap();
        let target = resource_catalog.resolve("seed_target").unwrap();
        let recipe_catalog = synthetic_recipe_catalog(
            &resource_catalog,
            vec![
                recipe_asset("refine_seed_0", &[("seed_root", 1)], &[("seed_mid_1", 1)]),
                recipe_asset("refine_seed_1", &[("seed_mid_1", 1)], &[("seed_mid_2", 1)]),
                recipe_asset("refine_seed_2", &[("seed_mid_2", 1)], &[("seed_mid_3", 1)]),
                recipe_asset("refine_seed_3", &[("seed_mid_3", 1)], &[("seed_mid_4", 1)]),
                recipe_asset("refine_seed_4", &[("seed_mid_4", 1)], &[("seed_mid_5", 1)]),
                recipe_asset("refine_seed_5", &[("seed_mid_5", 1)], &[("seed_target", 1)]),
            ],
        );
        let summary = summary_with(&[(root, 4)]);

        let plan = build_recipe_runs_for_target_resource_deficit(
            &summary,
            target,
            4,
            &HashMap::new(),
            &recipe_catalog,
        );

        assert!(plan.recipe_runs.is_empty());
        assert!(plan.chain_blockers.contains(&RecipeChainBlockerInfo {
            target_resource: target,
            source_resource: Some(root),
            next_recipe: None,
            blocker: FoodRecipeChainBlockerKind::NoViableChain,
        }));
    }

    #[test]
    fn procurement_requests_request_crop_sources_only_for_survival_gap_beyond_ready_food() {
        let snapshot = authored_food_snapshot(&[], 3, 2);

        assert_eq!(snapshot.direct_edible_deficit, 4);
        assert_eq!(snapshot.survival_target, 6);
        assert_eq!(snapshot.survival_deficit, 6);
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableCropSurvival),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::RENEWABLE_CROP_FOOD,
                amount: 2,
                bucket: FoodProcurementBucket::RenewableCropSurvival,
            }
        );
    }

    #[test]
    fn procurement_requests_skip_crop_sources_when_owned_processing_can_cover_survival() {
        let snapshot = authored_food_snapshot(&[(test_id("barley_sheaf"), 6)], 3, 2);

        assert_eq!(snapshot.emergency_owned, 6);
        assert_eq!(snapshot.survival_owned, 3);
        assert_eq!(snapshot.survival_target, 6);
        assert_eq!(snapshot.survival_deficit, 3);
        assert_eq!(snapshot.fresh_deficit, 4);
        assert_eq!(snapshot.preserved_deficit, 2);
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::DirectEdibleHarvest),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::FRESH_HARVEST_FOOD,
                amount: 4,
                bucket: FoodProcurementBucket::DirectEdibleHarvest,
            }
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableCropSurvival),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::RENEWABLE_CROP_FOOD,
                amount: 0,
                bucket: FoodProcurementBucket::RenewableCropSurvival,
            }
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableStableRaw),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::RENEWABLE_RAW_FOOD,
                amount: 2,
                bucket: FoodProcurementBucket::RenewableStableRaw,
            }
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::FiniteStableRaw),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::FINITE_RAW_FOOD,
                amount: 2,
                bucket: FoodProcurementBucket::FiniteStableRaw,
            }
        );
    }

    #[test]
    fn procurement_requests_suppress_crop_and_raw_pressure_when_stores_are_sufficient() {
        let snapshot = authored_food_snapshot(
            &[(test_id("cooked_fish"), 4), (test_id("dried_meat"), 2)],
            3,
            2,
        );

        assert_eq!(snapshot.fresh_deficit, 0);
        assert_eq!(snapshot.preserved_deficit, 0);
        assert_eq!(snapshot.survival_deficit, 0);
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableCropSurvival).amount,
            0
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableStableRaw).amount,
            0
        );
    }

    #[test]
    fn food_demand_snapshot_uses_food_security_categories_for_barley_states() {
        let dried_only = authored_food_snapshot(&[(test_id("dried_fish"), 2)], 3, 2);
        assert_eq!(dried_only.direct_edible_owned, 2);
        assert_eq!(dried_only.direct_edible_deficit, 2);
        assert_eq!(dried_only.stable_ready_owned, 2);
        assert_eq!(dried_only.stable_reserve_deficit, 0);
        assert_eq!(dried_only.fresh_owned, 2);
        assert_eq!(dried_only.preserved_owned, 2);
        assert_eq!(dried_only.emergency_owned, 0);
        assert_eq!(dried_only.total_recipe_runs(), 0);

        let porridge_only = authored_food_snapshot(&[(test_id("barley_porridge"), 4)], 3, 2);
        assert_eq!(porridge_only.direct_edible_owned, 4);
        assert_eq!(porridge_only.direct_edible_deficit, 0);
        assert_eq!(porridge_only.stable_ready_owned, 0);
        assert_eq!(porridge_only.stable_reserve_deficit, 2);
        assert_eq!(porridge_only.emergency_owned, 0);
        assert_eq!(porridge_only.total_recipe_runs(), 0);

        let grain_only = authored_food_snapshot(&[(test_id("barley_grain"), 6)], 3, 2);
        assert_eq!(
            grain_only.recipe_runs(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            4
        );
        assert_eq!(grain_only.direct_edible_owned, 0);
        assert_eq!(grain_only.direct_edible_deficit, 4);
        assert_eq!(grain_only.stable_ready_owned, 0);
        assert_eq!(grain_only.stable_reserve_deficit, 2);
        assert_eq!(grain_only.practical_stable_convertible_owned, 6);
        assert_eq!(grain_only.emergency_owned, 0);
        assert!(
            grain_only
                .chain_blockers()
                .contains(&FoodRecipeChainBlockerInfo {
                    output_kind: FoodDemandOutputKind::Preserved,
                    source_resource: Some(test_id("barley_grain")),
                    next_recipe: None,
                    blocker: FoodRecipeChainBlockerKind::NoViableChain,
                })
        );

        let sheaves_only = authored_food_snapshot(&[(test_id("barley_sheaf"), 6)], 3, 2);
        assert_eq!(
            sheaves_only.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            4
        );
        assert_eq!(sheaves_only.direct_edible_owned, 0);
        assert_eq!(sheaves_only.stable_ready_owned, 0);
        assert_eq!(sheaves_only.emergency_owned, 6);

        let grain_plus_porridge = authored_food_snapshot(
            &[
                (test_id("barley_grain"), 6),
                (test_id("barley_porridge"), 4),
            ],
            3,
            2,
        );
        assert_eq!(grain_plus_porridge.direct_edible_owned, 4);
        assert_eq!(grain_plus_porridge.direct_edible_deficit, 0);
        assert_eq!(grain_plus_porridge.stable_ready_owned, 0);
        assert_eq!(grain_plus_porridge.stable_reserve_deficit, 2);
        assert_eq!(grain_plus_porridge.emergency_owned, 0);
        assert_eq!(
            grain_plus_porridge.recipe_runs(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            0
        );
    }

    #[test]
    fn food_demand_snapshot_uses_fetchable_public_ready_food_for_immediate_pressure() {
        let summary = summary_with_details(&[(test_id("cooked_fish"), 4, 4, 0)]);
        let snapshot =
            authored_food_snapshot_from_summary_with_context(&summary, 3, 2, Default::default());

        assert_eq!(snapshot.direct_edible_owned, 4);
        assert_eq!(snapshot.total_direct_edible_owned, 4);
        assert_eq!(snapshot.direct_edible_deficit, 0);
        assert_eq!(snapshot.stranded_output_ready_owned, 0);
        assert_eq!(snapshot.pending_ready_to_unload_owned, 0);
    }

    #[test]
    fn food_demand_snapshot_keeps_output_only_ready_food_out_of_public_meal_pressure() {
        let summary = summary_with_details(&[(test_id("dried_fish"), 4, 0, 0)]);
        let workstations = [workstation_food_snapshot(
            &[(test_id("dried_fish"), 4)],
            &[],
        )];
        let snapshot = authored_food_snapshot_from_summary_with_context(
            &summary,
            3,
            2,
            FoodDemandProjectionContext {
                workstations: &workstations,
                ..Default::default()
            },
        );

        assert_eq!(snapshot.direct_edible_owned, 0);
        assert_eq!(snapshot.stable_ready_owned, 0);
        assert_eq!(snapshot.total_direct_edible_owned, 4);
        assert_eq!(snapshot.stranded_output_ready_owned, 4);
        assert_eq!(snapshot.pending_ready_to_unload_owned, 0);
        assert_eq!(snapshot.direct_edible_deficit, 4);
        assert_eq!(snapshot.stable_reserve_deficit, 2);
    }

    #[test]
    fn food_demand_snapshot_keeps_pending_unload_food_out_of_public_meal_pressure() {
        let summary = summary_with_details(&[(test_id("dried_fish"), 2, 0, 0)]);
        let workstations = [workstation_food_snapshot(
            &[],
            &[(0, &[(test_id("dried_fish"), 2)])],
        )];
        let snapshot = authored_food_snapshot_from_summary_with_context(
            &summary,
            3,
            2,
            FoodDemandProjectionContext {
                workstations: &workstations,
                ..Default::default()
            },
        );

        assert_eq!(snapshot.direct_edible_owned, 0);
        assert_eq!(snapshot.stable_ready_owned, 0);
        assert_eq!(snapshot.total_direct_edible_owned, 2);
        assert_eq!(snapshot.stranded_output_ready_owned, 0);
        assert_eq!(snapshot.pending_ready_to_unload_owned, 2);
        assert_eq!(snapshot.direct_edible_deficit, 4);
        assert_eq!(snapshot.stable_reserve_deficit, 2);
    }

    #[test]
    fn food_demand_snapshot_routes_processing_when_only_raw_fish_is_public() {
        let summary = summary_with_details(&[(test_id("raw_fish"), 4, 4, 0)]);
        let snapshot =
            authored_food_snapshot_from_summary_with_context(&summary, 3, 2, Default::default());

        assert_eq!(snapshot.direct_edible_owned, 0);
        assert_eq!(snapshot.total_direct_edible_owned, 0);
        assert_eq!(snapshot.direct_edible_deficit, 4);
        assert!(snapshot.total_recipe_runs() > 0);
        assert!(snapshot.recipe_runs(crate::gameplay::crafting::COOK_FISH) > 0);
    }

    #[test]
    fn food_demand_snapshot_counts_mixed_public_and_output_food_separately() {
        let summary = summary_with_details(&[(test_id("cooked_fish"), 4, 2, 0)]);
        let workstations = [workstation_food_snapshot(
            &[(test_id("cooked_fish"), 2)],
            &[],
        )];
        let snapshot = authored_food_snapshot_from_summary_with_context(
            &summary,
            3,
            2,
            FoodDemandProjectionContext {
                workstations: &workstations,
                ..Default::default()
            },
        );

        assert_eq!(snapshot.direct_edible_owned, 2);
        assert_eq!(snapshot.total_direct_edible_owned, 4);
        assert_eq!(snapshot.stranded_output_ready_owned, 2);
        assert_eq!(snapshot.direct_edible_deficit, 2);
    }

    #[test]
    fn food_demand_snapshot_treats_protected_grain_as_unavailable_for_food_conversion() {
        let barley_grain = test_id("barley_grain");
        let protected_dual_use_amounts = BTreeMap::from([(barley_grain, 4)]);
        let snapshot = authored_food_snapshot_with_context(
            &[(barley_grain, 4)],
            3,
            2,
            FoodDemandProjectionContext {
                protected_dual_use_amounts: Some(&protected_dual_use_amounts),
                ..default()
            },
        );

        assert_eq!(snapshot.direct_edible_owned, 0);
        assert_eq!(snapshot.direct_edible_deficit, 4);
        assert_eq!(snapshot.stable_ready_owned, 0);
        assert_eq!(snapshot.stable_reserve_deficit, 2);
        assert_eq!(snapshot.practical_stable_convertible_owned, 0);
        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            0
        );
        assert_eq!(snapshot.recipe_source_usage(barley_grain), 0);
    }

    #[test]
    fn food_demand_snapshot_skips_locked_barley_food_chains_for_practical_planning() {
        let unlock_state = {
            let mut unlocks = SettlementUnlockState::default();
            assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
            unlocks
        };
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let built_workstations =
            vec![crate::gameplay::construction::prelude::BuildingContentId::from("campfire")];
        let snapshot = authored_food_snapshot_with_context(
            &[(test_id("barley_grain"), 6)],
            3,
            2,
            FoodDemandProjectionContext {
                unlock_state: Some(&unlock_state),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            0
        );
        assert_eq!(snapshot.practical_stable_convertible_owned, 0);
    }

    #[test]
    fn food_demand_snapshot_skips_blocked_barley_food_chains_without_a_campfire() {
        let unlock_state = {
            let mut unlocks = SettlementUnlockState::default();
            assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
            assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION));
            unlocks
        };
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let built_workstations = Vec::new();
        let snapshot = authored_food_snapshot_with_context(
            &[(test_id("barley_sheaf"), 6)],
            3,
            2,
            FoodDemandProjectionContext {
                unlock_state: Some(&unlock_state),
                construction_catalog: Some(&construction_catalog),
                built_workstations: Some(&built_workstations),
                ..default()
            },
        );

        assert_eq!(
            snapshot.recipe_runs(crate::gameplay::crafting::THRESH_BARLEY_SHEAVES),
            0
        );
        assert_eq!(snapshot.practical_stable_convertible_owned, 0);
    }

    #[test]
    fn baseline_current_food_model_protects_grain_needed_for_food_before_seed_use() {
        let barley_grain = test_id("barley_grain");
        let food_demand = authored_food_snapshot(&[(barley_grain, 4)], 3, 2);

        let (_crop_catalog, snapshot) = authored_seed_snapshot_with_summary(
            &[SeedDemandFieldRow {
                crop: CropId::from_authored_key("barley"),
                area: 4,
                lifecycle_stage: FieldLifecycleStage::Prepared,
            }],
            Season::Spring,
            &[(barley_grain, 4)],
            &[],
            &[(barley_grain, 4)],
            &food_demand,
        );

        assert_eq!(
            food_demand.recipe_runs(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE),
            4
        );
        assert_eq!(food_demand.recipe_source_usage(barley_grain), 4);
        assert_eq!(snapshot.food_protected_for_resource(barley_grain), 4);
        assert_eq!(snapshot.public_available_for_seed(barley_grain), 0);
        assert_eq!(snapshot.outstanding_for_resource(barley_grain), 4);
    }

    #[test]
    fn procurement_requests_keep_stable_raw_pressure_when_survival_is_covered_by_fresh_food() {
        let snapshot = authored_food_snapshot(&[(test_id("cooked_fish"), 6)], 3, 2);

        assert_eq!(snapshot.fresh_deficit, 0);
        assert_eq!(snapshot.preserved_deficit, 2);
        assert_eq!(snapshot.survival_deficit, 0);
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableCropSurvival).amount,
            0
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableStableRaw),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::RENEWABLE_RAW_FOOD,
                amount: 2,
                bucket: FoodProcurementBucket::RenewableStableRaw,
            }
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::FiniteStableRaw),
            FoodProcurementRequest {
                selector_key: economy_policy_selectors::FINITE_RAW_FOOD,
                amount: 2,
                bucket: FoodProcurementBucket::FiniteStableRaw,
            }
        );
        assert_eq!(snapshot.finite_raw_stable_reserve_demand(), 2);
    }

    #[test]
    fn procurement_requests_skip_crop_gathering_when_owned_processing_can_cover_food_pressure() {
        let snapshot = authored_food_snapshot(&[(test_id("barley_grain"), 6)], 3, 2);

        assert!(snapshot.total_recipe_runs() > 0);
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableCropSurvival).amount,
            0
        );
    }

    #[test]
    fn procurement_requests_keep_direct_harvest_pressure_when_raw_fish_only_covers_processing() {
        let snapshot = authored_food_snapshot(&[(test_id("raw_fish"), 6)], 3, 2);

        assert_eq!(snapshot.direct_edible_deficit, 4);
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::DirectEdibleHarvest).amount,
            4
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableStableRaw).amount,
            0
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::FiniteStableRaw).amount,
            0
        );
    }

    #[test]
    fn procurement_requests_keep_uncovered_raw_pressure_when_owned_fish_is_insufficient() {
        let snapshot = authored_food_snapshot(&[(test_id("raw_fish"), 5)], 3, 2);

        assert_eq!(
            snapshot.recipe_source_usage_for_output(
                test_id("raw_fish"),
                FoodDemandOutputKind::Preserved,
            ),
            1
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::RenewableStableRaw).amount,
            1
        );
        assert_eq!(
            procurement_request(&snapshot, FoodProcurementBucket::FiniteStableRaw).amount,
            1
        );
    }

    #[test]
    fn build_food_demand_snapshot_counts_emergency_food_without_reducing_normal_deficits() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        let economy_policy =
            EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog).unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let summary = summary_with(&[
            (test_id("berries"), 1),
            (test_id("dried_meat"), 1),
            (test_id("barley_sheaf"), 2),
        ]);
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let snapshot = build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &recipe_catalog,
        );

        assert_eq!(snapshot.direct_edible_deficit, 2);
        assert_eq!(snapshot.stable_reserve_deficit, 1);
        assert!(snapshot.emergency_fallback_active);
        assert_eq!(snapshot.fresh_deficit, 2);
        assert_eq!(snapshot.preserved_deficit, 1);
        assert_eq!(snapshot.emergency_owned, 2);
        assert_eq!(snapshot.survival_owned, 3);
        assert_eq!(snapshot.survival_deficit, 3);
    }
}
