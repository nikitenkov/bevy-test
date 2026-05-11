use crate::prelude::*;

use super::{RecipeCatalog, RecipeDefinition, RecipeId};

pub const MAX_RECIPE_CHAIN_DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FoodChainOutputKind {
    Fresh,
    Preserved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodRecipeChainBlockerKind {
    MissingInputs,
    NoViableChain,
    AmbiguousChain,
    CyclicChain,
    ZeroMealValueOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodRecipeChainPlan {
    pub output_kind: FoodChainOutputKind,
    pub target_resource: ResourceId,
    pub next_recipe: RecipeId,
    pub meal_value_per_run: u32,
    pub source_units_per_run: u32,
    pub hops: usize,
}

#[derive(Debug)]
pub struct FoodRecipeChainPlanner {
    direct_maps: HashMap<FoodChainOutputKind, HashMap<ResourceId, Vec<RecipeChainDirectPlan>>>,
    transform_map: HashMap<ResourceId, Vec<RecipeChainTransform>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecipeChainDirectPlan {
    recipe: RecipeId,
    target_resource: ResourceId,
    meal_value_per_run: u32,
    source_units_per_run: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecipeChainTransform {
    next_resource: ResourceId,
    recipe: RecipeId,
    source_units_per_run: u32,
}

struct RecipeChainSearch<'a> {
    output_kind: FoodChainOutputKind,
    direct_map: &'a HashMap<ResourceId, Vec<RecipeChainDirectPlan>>,
    transform_map: &'a HashMap<ResourceId, Vec<RecipeChainTransform>>,
}

pub fn is_food_processing_input(resource: ResourceId, resource_catalog: &ResourceCatalog) -> bool {
    resource_catalog.has_semantic(resource, resource_semantics::RAW_INGREDIENT)
        || resource_catalog.has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE)
}

impl FoodRecipeChainPlanner {
    pub fn new(resource_catalog: &ResourceCatalog, recipe_catalog: &RecipeCatalog) -> Self {
        Self {
            direct_maps: build_food_processing_recipe_maps(resource_catalog, recipe_catalog),
            transform_map: build_food_processing_transform_map(resource_catalog, recipe_catalog),
        }
    }

    pub fn choose_plan(
        &self,
        resource: ResourceId,
        output_kind: FoodChainOutputKind,
    ) -> Result<FoodRecipeChainPlan, FoodRecipeChainBlockerKind> {
        let empty_direct_map = HashMap::new();
        let search = RecipeChainSearch {
            output_kind,
            direct_map: self
                .direct_maps
                .get(&output_kind)
                .unwrap_or(&empty_direct_map),
            transform_map: &self.transform_map,
        };

        search.choose_plan(resource, MAX_RECIPE_CHAIN_DEPTH, &mut Vec::new())
    }
}

fn recipe_food_output_kind(
    recipe: &'static RecipeDefinition,
    resource_catalog: &ResourceCatalog,
) -> Option<FoodChainOutputKind> {
    let mut output_kind = None;

    for output in recipe.outputs {
        let next_kind =
            if resource_catalog.has_semantic(output.resource, resource_semantics::FRESH_EDIBLE) {
                Some(FoodChainOutputKind::Fresh)
            } else if resource_catalog
                .has_semantic(output.resource, resource_semantics::PRESERVED_EDIBLE)
            {
                Some(FoodChainOutputKind::Preserved)
            } else {
                None
            };

        match (output_kind, next_kind) {
            (None, Some(kind)) => output_kind = Some(kind),
            (Some(current), Some(next)) if current != next => return None,
            _ => {}
        }
    }

    output_kind
}

fn recipe_primary_food_output(
    recipe: &'static RecipeDefinition,
    resource_catalog: &ResourceCatalog,
    output_kind: FoodChainOutputKind,
) -> Option<ResourceId> {
    let mut target_resource = None;

    for output in recipe.outputs {
        let matches_kind = match output_kind {
            FoodChainOutputKind::Fresh => {
                resource_catalog.has_semantic(output.resource, resource_semantics::FRESH_EDIBLE)
            }
            FoodChainOutputKind::Preserved => {
                resource_catalog.has_semantic(output.resource, resource_semantics::PRESERVED_EDIBLE)
            }
        };
        if !matches_kind {
            continue;
        }

        match target_resource {
            None => target_resource = Some(output.resource),
            Some(current) if current == output.resource => {}
            Some(_) => return None,
        }
    }

    target_resource
}

fn recipe_food_processing_input(
    recipe: &'static RecipeDefinition,
    resource_catalog: &ResourceCatalog,
) -> Option<ResourceAmount> {
    if recipe.inputs.len() != 1 {
        return None;
    }

    let input = recipe.inputs[0];
    (input.amount == 1 && is_food_processing_input(input.resource, resource_catalog))
        .then_some(input)
}

fn build_food_processing_recipe_maps(
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> HashMap<FoodChainOutputKind, HashMap<ResourceId, Vec<RecipeChainDirectPlan>>> {
    let mut map = HashMap::new();

    for (recipe, definition) in recipe_catalog.entries() {
        let Some(input) = recipe_food_processing_input(definition, resource_catalog) else {
            continue;
        };
        let Some(output_kind) = recipe_food_output_kind(definition, resource_catalog) else {
            continue;
        };
        let Some(target_resource) =
            recipe_primary_food_output(definition, resource_catalog, output_kind)
        else {
            continue;
        };
        let meal_value_per_run = meal_value_per_run(recipe, resource_catalog, recipe_catalog);

        map.entry(output_kind)
            .or_insert_with(HashMap::new)
            .entry(input.resource)
            .or_insert_with(Vec::new)
            .push(RecipeChainDirectPlan {
                recipe,
                target_resource,
                meal_value_per_run,
                source_units_per_run: input.amount,
            });
    }

    map
}

fn build_food_processing_transform_map(
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> HashMap<ResourceId, Vec<RecipeChainTransform>> {
    let mut map = HashMap::new();

    for (recipe, definition) in recipe_catalog.entries() {
        let Some(input) = recipe_food_processing_input(definition, resource_catalog) else {
            continue;
        };
        if recipe_food_output_kind(definition, resource_catalog).is_some() {
            continue;
        }
        if definition.outputs.len() != 1 || definition.outputs[0].amount != 1 {
            continue;
        }

        let output_resource = definition.outputs[0].resource;
        if !is_food_processing_input(output_resource, resource_catalog) {
            continue;
        }

        map.entry(input.resource)
            .or_insert_with(Vec::new)
            .push(RecipeChainTransform {
                next_resource: output_resource,
                recipe,
                source_units_per_run: input.amount,
            });
    }

    map
}

fn meal_value_per_run(
    recipe: RecipeId,
    resource_catalog: &ResourceCatalog,
    recipe_catalog: &RecipeCatalog,
) -> u32 {
    recipe_catalog
        .definition(recipe)
        .outputs
        .iter()
        .filter_map(|output| {
            resource_catalog.food_meal_value_for_amount(output.resource, output.amount)
        })
        .sum::<u32>()
}

impl RecipeChainSearch<'_> {
    fn choose_plan(
        &self,
        resource: ResourceId,
        remaining_depth: usize,
        visited: &mut Vec<ResourceId>,
    ) -> Result<FoodRecipeChainPlan, FoodRecipeChainBlockerKind> {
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
                if direct.meal_value_per_run == 0 || direct.source_units_per_run == 0 {
                    saw_zero_meal = true;
                    continue;
                }

                candidates.push(FoodRecipeChainPlan {
                    output_kind: self.output_kind,
                    target_resource: direct.target_resource,
                    next_recipe: direct.recipe,
                    meal_value_per_run: direct.meal_value_per_run,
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
                    Ok(plan) => candidates.push(FoodRecipeChainPlan {
                        next_recipe: transform.recipe,
                        source_units_per_run: transform.source_units_per_run,
                        hops: plan.hops + 1,
                        ..plan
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
            .unwrap_or_default();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::crafting::{RecipeCatalogAsset, THRESH_BARLEY_SHEAVES};

    #[test]
    fn planner_finds_barley_sheaf_chain_to_porridge() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let planner = FoodRecipeChainPlanner::new(&resource_catalog, &recipe_catalog);

        let plan = planner
            .choose_plan(test_id("barley_sheaf"), FoodChainOutputKind::Fresh)
            .unwrap();

        assert_eq!(plan.target_resource, test_id("barley_porridge"));
        assert_eq!(plan.next_recipe, THRESH_BARLEY_SHEAVES);
        assert_eq!(plan.meal_value_per_run, 10);
        assert_eq!(plan.source_units_per_run, 1);
        assert_eq!(plan.hops, 2);
    }

    #[test]
    fn planner_finds_preserved_raw_fish_output() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let recipe_catalog = RecipeCatalog::load_from_assets(&resource_catalog).unwrap();
        let planner = FoodRecipeChainPlanner::new(&resource_catalog, &recipe_catalog);

        let plan = planner
            .choose_plan(test_id("raw_fish"), FoodChainOutputKind::Preserved)
            .unwrap();

        assert_eq!(plan.target_resource, test_id("dried_fish"));
        assert_eq!(plan.next_recipe, DRY_FISH);
        assert_eq!(plan.source_units_per_run, 1);
        assert_eq!(plan.meal_value_per_run, 10);
        assert_eq!(plan.hops, 1);
    }

    #[test]
    fn planner_reports_missing_chain_when_recipes_are_absent() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let recipe_catalog =
            RecipeCatalog::from_asset(RecipeCatalogAsset { recipes: vec![] }, &resource_catalog)
                .unwrap();
        let planner = FoodRecipeChainPlanner::new(&resource_catalog, &recipe_catalog);

        assert_eq!(
            planner.choose_plan(test_id("barley_grain"), FoodChainOutputKind::Fresh),
            Err(FoodRecipeChainBlockerKind::NoViableChain)
        );
    }
}
