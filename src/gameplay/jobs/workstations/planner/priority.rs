use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodPipelineStage {
    WorkbenchInput,
    StationStockInput,
    Execution,
    OutputUnload,
    CleanupUnblocker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FoodPipelinePriorityKind {
    ImmediateReadyFood,
    StableReserve,
    NonFood,
}

#[derive(Clone, Copy)]
pub struct FoodPipelinePriorityContext<'a> {
    pub food_demand: &'a crate::gameplay::jobs::demand::FoodDemandSnapshot,
    pub food_chain_recipe: bool,
    pub resource_catalog: &'a ResourceCatalog,
    pub taxonomy_queries: &'a crate::gameplay::catalog::ResourceTaxonomyQueryService,
    pub work_category: WorkCategory,
    pub labor_priority: i32,
    pub stage: FoodPipelineStage,
    pub target_deficit: u32,
}

pub fn food_pipeline_priority_inputs_for_recipe(
    recipe: &crate::gameplay::crafting::RecipeDefinition,
    context: FoodPipelinePriorityContext<'_>,
) -> JobPriorityInputs {
    let kind = classify_recipe_priority_kind(
        recipe,
        context.food_demand,
        context.food_chain_recipe,
        context.target_deficit,
        context.resource_catalog,
        context.taxonomy_queries,
    );
    food_pipeline_priority_inputs(
        kind,
        context.work_category,
        context.labor_priority,
        context.stage,
        context.target_deficit,
    )
}

pub fn food_pipeline_priority_inputs_for_output_resource(
    resource: ResourceId,
    context: FoodPipelinePriorityContext<'_>,
) -> JobPriorityInputs {
    let kind = classify_resource_priority_kind(
        resource,
        context.food_demand,
        context.resource_catalog,
        context.taxonomy_queries,
    );
    food_pipeline_priority_inputs(
        kind,
        context.work_category,
        context.labor_priority,
        context.stage,
        context.target_deficit,
    )
}

fn food_pipeline_priority_inputs(
    kind: FoodPipelinePriorityKind,
    work_category: WorkCategory,
    labor_priority: i32,
    stage: FoodPipelineStage,
    target_deficit: u32,
) -> JobPriorityInputs {
    let urgency = food_pipeline_stage_urgency(kind, stage);

    JobPriorityInputs::new_with_urgency(work_category, labor_priority, urgency, target_deficit)
}

fn food_pipeline_stage_urgency(
    kind: FoodPipelinePriorityKind,
    stage: FoodPipelineStage,
) -> JobUrgency {
    match (kind, stage) {
        (FoodPipelinePriorityKind::ImmediateReadyFood, FoodPipelineStage::OutputUnload) => {
            JobUrgency::ImmediateFoodAccess
        }
        (FoodPipelinePriorityKind::ImmediateReadyFood, FoodPipelineStage::StationStockInput)
        | (FoodPipelinePriorityKind::StableReserve, FoodPipelineStage::StationStockInput)
        | (FoodPipelinePriorityKind::NonFood, FoodPipelineStage::WorkbenchInput)
        | (FoodPipelinePriorityKind::NonFood, FoodPipelineStage::Execution)
        | (FoodPipelinePriorityKind::NonFood, FoodPipelineStage::OutputUnload)
        | (FoodPipelinePriorityKind::NonFood, FoodPipelineStage::CleanupUnblocker) => {
            JobUrgency::Normal
        }
        (FoodPipelinePriorityKind::ImmediateReadyFood, FoodPipelineStage::WorkbenchInput)
        | (FoodPipelinePriorityKind::ImmediateReadyFood, FoodPipelineStage::Execution)
        | (FoodPipelinePriorityKind::ImmediateReadyFood, FoodPipelineStage::CleanupUnblocker)
        | (FoodPipelinePriorityKind::StableReserve, FoodPipelineStage::WorkbenchInput)
        | (FoodPipelinePriorityKind::StableReserve, FoodPipelineStage::Execution)
        | (FoodPipelinePriorityKind::StableReserve, FoodPipelineStage::OutputUnload)
        | (FoodPipelinePriorityKind::StableReserve, FoodPipelineStage::CleanupUnblocker) => {
            JobUrgency::PipelineUnblocker
        }
        (FoodPipelinePriorityKind::NonFood, FoodPipelineStage::StationStockInput) => {
            JobUrgency::Reserve
        }
    }
}

fn classify_recipe_priority_kind(
    recipe: &crate::gameplay::crafting::RecipeDefinition,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    food_chain_recipe: bool,
    target_deficit: u32,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
) -> FoodPipelinePriorityKind {
    let outputs_immediate = recipe
        .outputs
        .iter()
        .any(|output| taxonomy_queries.is_immediate_edible_food(resource_catalog, output.resource));
    let outputs_stable = recipe
        .outputs
        .iter()
        .any(|output| taxonomy_queries.is_stable_food(resource_catalog, output.resource));

    if food_chain_recipe {
        if food_demand.direct_edible_deficit > 0 {
            return FoodPipelinePriorityKind::ImmediateReadyFood;
        }
        if food_demand.stable_reserve_deficit > 0 {
            return FoodPipelinePriorityKind::StableReserve;
        }
        if target_deficit > 0 && outputs_immediate {
            return FoodPipelinePriorityKind::ImmediateReadyFood;
        }
        if target_deficit > 0 && outputs_stable {
            return FoodPipelinePriorityKind::StableReserve;
        }
    }

    if food_demand.direct_edible_deficit > 0 && outputs_immediate {
        return FoodPipelinePriorityKind::ImmediateReadyFood;
    }

    if food_demand.stable_reserve_deficit > 0 && outputs_stable {
        return FoodPipelinePriorityKind::StableReserve;
    }

    if target_deficit > 0 && outputs_immediate {
        return FoodPipelinePriorityKind::ImmediateReadyFood;
    }

    if target_deficit > 0 && outputs_stable {
        return FoodPipelinePriorityKind::StableReserve;
    }

    FoodPipelinePriorityKind::NonFood
}

fn classify_resource_priority_kind(
    resource: ResourceId,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
) -> FoodPipelinePriorityKind {
    if food_demand.direct_edible_deficit > 0
        && taxonomy_queries.is_immediate_edible_food(resource_catalog, resource)
    {
        return FoodPipelinePriorityKind::ImmediateReadyFood;
    }

    if food_demand.stable_reserve_deficit > 0
        && taxonomy_queries.is_stable_food(resource_catalog, resource)
    {
        return FoodPipelinePriorityKind::StableReserve;
    }

    FoodPipelinePriorityKind::NonFood
}
